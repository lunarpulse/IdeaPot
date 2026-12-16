// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Story 5.7 S-09 impact review against the in-memory ledger: every change
//! with a recorded cause is one row per source event, newest first, followed
//! by the claims, objections, the viewer's own understanding check, the
//! decision and its agreement just before the change, the official version
//! current then, its executions, marked artifacts and affected people. The
//! read takes one workbench snapshot and one light access re-check, reads
//! each body once, names members by handle (`a former member` once they
//! left), carries no identifier but claim ids and visible material ids, and
//! differs between members only in their own check. Forged or hidden sources
//! are unverified rows without details; outsiders cannot tell the topic from
//! a missing one.

use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicU64, Ordering},
        Arc, Mutex,
    },
    time::Duration,
};

use async_trait::async_trait;
use ideapot_application::{
    agreement::decision_stream_id,
    canonicalize, fold_executions, handle_agreement, handle_membership, handle_open_topic,
    handle_share_items, handle_understanding, handle_workbench, official_stream_id,
    officialize_decision, record_execution_progress, register_execution,
    services::artifact_handler::{handle_link_artifact, ArtifactLinkPorts, ArtifactLinkRequest},
    state_execution_judgment,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::uuids,
    },
    AccessReadPort, Actor, ActorKind, AlignmentInvalidated, ArtifactImported,
    AttachmentReservation, BlobKey, ChangeCause, ChangeCauseKind, ChangeTarget, ClockPort,
    CommitBatch, CommitPort, ContentRef, ContentStorePort, ContentWrite, DomainEvent, EventHeader,
    ExecutionEvent, ExecutionJudgment, ExecutionService, ExpectedStreamVersion, IdempotencyKey,
    IdempotencyRecord, ImpactReviewService, MaterialAttachment, MaterialAudience, MembershipAction,
    MembershipRequest, ObjectionRaised, OfficializeDecisionRequest, OpenTopicRequest, PortError,
    Principal, RecordExecutionProgressRequest, RecordedDomainEvent, RegisterExecutionRequest,
    Reversibility, ShareItemsPorts, SharingService, SourceKind, SourceRef,
    StateExecutionJudgmentRequest, TopicAccessSnapshot, TopicCommandPorts, TopicContextAdvanced,
    UnderstandingReads, Uuid, WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_kernel::canonical::Hash;
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    ExecutionJudgmentRequestWire, ExecutionJudgmentWire, ExecutionStateWire,
    ImpactAgreementOutcomeWire, ImpactAgreementWire, ImpactArtifactWire, ImpactCauseKindWire,
    ImpactChangeWire, ImpactClaimReviewWire, ImpactClaimRoleWire, ImpactClaimWire,
    ImpactCurrentWire, ImpactDecisionWire, ImpactExecutionWire, ImpactObjectionStatusWire,
    ImpactObjectionWire, ImpactOfficialRecordWire, ImpactOfficialWire, ImpactPersonWire,
    ImpactReconsiderationWire, ImpactResolutionWire, ImpactReviewWire, ImpactUnderstandingWire,
    JudgmentRequestEffectWire, MaterialCitationWire, ReconsiderationStatusWire, ReversibilityWire,
    RoundStatusWire, WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
};
use tokio::sync::oneshot;

use ideapot_application::ExecutionJudgment::{Maintain, Stop};
use ImpactAgreementOutcomeWire::{Agreement, NoAgreement, TooFewRelatedMembers};
use ImpactCauseKindWire::{
    ClaimCorrected, InvariantRevised, MaterialAccessLost, MaterialRevised, MaterialWithdrawn,
    PremiseChanged, Unverified,
};
use ImpactClaimReviewWire::{NotApplicable, ReviewNeeded, ReviewedSince};
use ImpactClaimRoleWire::{CitesSource, Corrected, DependsOnCorrected, Premise, PremiseChain};

/// Topic owner `owner`; not related, so the owner appears among the affected
/// people only as the required judge of affected executions.
const OWNER: u128 = 1;
/// Related member `zara`.
const A: u128 = 2;
/// Related member `mina`.
const B: u128 = 3;
/// Member `yuna`, never related.
const C: u128 = 4;
const OUTSIDER: u128 = 99;
const VIEWERS: [u128; 4] = [OWNER, A, B, C];

/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;
const MATERIAL: &str = "Pilot log";
const WORDING: &str = "Adopt a written-decision pilot";
const FORMER: &str = "a former member";
const VERIFIED: &str = "Verified fact";
const CONDITIONAL: &str = "Conditional assumption";
const UNCERTAINTY: &str = "Uncertainty";
const IF_PREMISE: &str = "If premise";
const NAME: &str = "Pilot rollout";

const X_TEXT: &str = "Pilot covers two teams";
const Y_TEXT: &str = "Lunch moved to noon";
const Z_TEXT: &str = "Both teams signed up";
const W_TEXT: &str = "One team remains";
const P_TEXT: &str = "Most decisions are written down";
const P_CONDITION: &str = "Confirm with the decision log audit";
const Q_TEXT: &str = "Teams keep meeting notes";
const OBJECTION: &str = "Only one team signed up";
/// Every related member's participation reason: S-09's participation scope
/// shows it to every member, as S-02 does.
const RELATION: &str = "Reviews the pilot";

/// Private texts: no impact review read may ever carry them.
const SECRET_ANSWER: &str = "SECRET_ALIGNMENT_ANSWER";
const SECRET_ALIGNMENT: &str = "SECRET_ALIGNMENT_REASON";
const SECRET_STATEMENT: &str = "SECRET_STATEMENT_REASON";
const SECRET_PRIVATE_TITLE: &str = "SECRET_PRIVATE_TITLE";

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

/// The read without the read time, the viewer's own checks, own "no change
/// needed" state and own participation-scope permissions: what every member
/// must read alike.
fn shared(mut wire: ImpactReviewWire) -> String {
    wire.read_at_micros = 0;
    for change in &mut wire.changes {
        change.my_understanding = None;
    }
    for reconsideration in &mut wire.reconsiderations {
        reconsideration.viewer_may_confirm = false;
        reconsideration.viewer_confirmed = false;
    }
    wire.scope.viewer_may_raise = false;
    wire.scope.viewer_open_objection = None;
    for objection in &mut wire.scope.objections {
        objection.viewer_may_judge = false;
    }
    serde_json::to_string(&wire).expect("impact DTO")
}

fn agreement(
    wording_version: u64,
    topic_version: u64,
    outcome: ImpactAgreementOutcomeWire,
    related: u64,
    agree: u64,
    agreed_by: &[&str],
) -> ImpactAgreementWire {
    ImpactAgreementWire {
        wording_version,
        topic_version,
        outcome,
        related,
        agree,
        agreed_by: agreed_by.iter().map(|handle| handle.to_string()).collect(),
    }
}

fn undetermined(before: ImpactAgreementWire) -> ImpactDecisionWire {
    ImpactDecisionWire {
        wording_version: before.wording_version,
        determined: false,
        premise_changes: Vec::new(),
        chain: Vec::new(),
        before,
    }
}

fn official(
    official_version: u64,
    wording_version: u64,
    topic_version: u64,
    replaced_by: Option<u64>,
    determined: bool,
) -> ImpactOfficialWire {
    ImpactOfficialWire {
        official_version,
        wording_version,
        topic_version,
        current: replaced_by.is_none(),
        replaced_by,
        determined,
        reconsideration: None,
    }
}

/// `official` as joined to reconsideration `number`, opened by the row's
/// change or added to its causes while it was already open.
fn reconsidered(official: ImpactOfficialWire, number: u64, opened: bool) -> ImpactOfficialWire {
    ImpactOfficialWire {
        reconsideration: Some(ImpactReconsiderationWire {
            reconsideration: number,
            opened_by_this_change: opened,
        }),
        ..official
    }
}

fn person(handle: &str, owner: bool, related: bool, assignee_of: &[u64]) -> ImpactPersonWire {
    ImpactPersonWire {
        handle: handle.into(),
        owner,
        related,
        assignee_of: assignee_of.to_vec(),
    }
}

/// The two related members, as every row without affected executions lists them.
fn related_people() -> Vec<ImpactPersonWire> {
    vec![
        person("mina", false, true, &[]),
        person("zara", false, true, &[]),
    ]
}

fn claim(
    claim_id: Uuid,
    text: &str,
    state: &str,
    previous_state: Option<&str>,
    role: ImpactClaimRoleWire,
    review: ImpactClaimReviewWire,
) -> ImpactClaimWire {
    ImpactClaimWire {
        claim_id,
        claim: text.into(),
        state: state.into(),
        previous_state: previous_state.map(Into::into),
        role,
        review,
    }
}

fn checked(at: u64, again: Option<u64>) -> Option<ImpactUnderstandingWire> {
    Some(ImpactUnderstandingWire {
        checked_at_topic_version: at,
        checked_again_at_topic_version: again,
    })
}

fn unverified(t: u64) -> String {
    format!("The topic context changed at Topic v{t}.")
}

fn revised(title: &str, from: u64) -> String {
    format!("“{title}” changed from v{from} to v{}.", from + 1)
}

/// A row with only its source fields set; tests fill in what it reaches.
fn row(t: u64, recorded_at_micros: i64) -> ImpactChangeWire {
    ImpactChangeWire {
        topic_version: t,
        topic_versions: vec![t],
        recorded_at_micros,
        kinds: Vec::new(),
        causes: Vec::new(),
        reason: None,
        changed_by: None,
        material_id: None,
        scope_objection: None,
        client_statement: None,
        claims: Vec::new(),
        objections: Vec::new(),
        my_understanding: None,
        decision: None,
        official: None,
        executions: Vec::new(),
        artifacts: Vec::new(),
        people: related_people(),
        client_review: None,
        concept_correction: None,
        generated_drafts: Vec::new(),
    }
}

/// Commits raw ledger facts, each with its given event id, and their bodies
/// on the current heads.
async fn commit_raw(
    store: &MemoryCommitPort,
    key: Uuid,
    recorded_at: i64,
    events: Vec<(Uuid, Uuid, DomainEvent)>,
    content_writes: Vec<ContentWrite>,
) {
    let existing = store.events();
    let mut expected = BTreeMap::new();
    for (stream, _, _) in &events {
        expected.entry(*stream).or_insert_with(|| {
            existing
                .iter()
                .filter(|recorded| recorded.header.stream_id == *stream)
                .count() as u64
        });
    }
    store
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
            content_writes,
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(OWNER),
                    command_type: "InjectedImpactFacts".into(),
                    scope_marker: "impact".into(),
                    key,
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .expect("injected commit");
}

/// Owner `owner` (not related), related members `zara` (A) and `mina` (B)
/// unless a test relates fewer, the unrelated member `yuna` (C); the owner's
/// Topic members material "Pilot log" and A's key question.
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
    material: Uuid,
    question: Uuid,
    commands: AtomicU64,
}

impl Fixture {
    async fn new() -> Self {
        Self::with_related(&[A, B]).await
    }

    async fn with_related(related: &[u128]) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for (member, handle) in [
            (OWNER, "owner"),
            (A, "zara"),
            (B, "mina"),
            (C, "yuna"),
            (OUTSIDER, "outsider"),
        ] {
            store.set_handle(id(member), handle);
        }
        let mut f = Self {
            store,
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(NOW_MS)),
            topic: Uuid::nil(),
            material: Uuid::nil(),
            question: Uuid::nil(),
            commands: AtomicU64::new(0),
        };
        f.topic = f.open_topic("Pilot").await;
        for member in [A, B, C] {
            f.member(member, MembershipAction::Admit).await;
        }
        for &member in related {
            f.relate(member).await;
        }
        f.material = f.register_material(OWNER, MATERIAL, "Topic members").await;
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

    async fn open_topic(&self, title: &str) -> Uuid {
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

    async fn member_in(&self, topic_id: Uuid, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(OWNER),
            MembershipRequest {
                command_id: self.command(),
                topic_id,
                member_id: id(member),
                action,
            },
        )
        .await
        .expect("membership");
    }

    async fn member(&self, member: u128, action: MembershipAction) {
        self.member_in(self.topic, member, action).await;
    }

    async fn relate(&self, member: u128) {
        self.member(
            member,
            MembershipAction::Relate {
                reason: RELATION.into(),
            },
        )
        .await;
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

    async fn workbench(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        self.workbench_in(self.topic, who, action)
            .await
            .expect("workbench command")
            .target_id
    }

    async fn register_material_in(
        &self,
        topic_id: Uuid,
        who: u128,
        title: &str,
        audience: &str,
    ) -> Uuid {
        self.workbench_in(
            topic_id,
            who,
            WorkbenchActionWire::RegisterMaterial {
                filename: "log.md".into(),
                title: title.into(),
                body: "Day one notes".into(),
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

    async fn register_material(&self, who: u128, title: &str, audience: &str) -> Uuid {
        self.register_material_in(self.topic, who, title, audience)
            .await
    }

    fn stream_count(&self, stream: Uuid) -> u64 {
        self.store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .count() as u64
    }

    /// The material's current version: one plus its revisions.
    fn material_version(&self, material: Uuid) -> u64 {
        1 + self
            .store
            .events()
            .iter()
            .filter(|recorded| {
                recorded.header.stream_id == material
                    && matches!(recorded.event, DomainEvent::MaterialRevised(_))
            })
            .count() as u64
    }

    fn citations(&self, materials: &[Uuid]) -> Vec<MaterialCitationWire> {
        materials
            .iter()
            .map(|&material_id| MaterialCitationWire {
                material_id,
                version: self.material_version(material_id),
            })
            .collect()
    }

    async fn record_claim(
        &self,
        body: &str,
        state: &str,
        condition: Option<&str>,
        cites: &[Uuid],
    ) -> Uuid {
        self.workbench(
            OWNER,
            WorkbenchActionWire::RecordClaim {
                body: body.into(),
                form: "Claim".into(),
                state: state.into(),
                evidence: self.citations(cites),
                condition: condition.map(Into::into),
                scope: None,
                review_result: (state == VERIFIED).then(|| "The cited source was checked.".into()),
                interprets: Vec::new(),
            },
        )
        .await
    }

    /// `claim` depends on `on`.
    async fn depends_on(&self, claim: Uuid, on: Uuid) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::RelateClaim {
                claim_id: claim,
                related_claim_id: on,
                kind: "Depends on".into(),
            },
        )
        .await;
    }

    /// The claim's record/review count.
    fn claim_version(&self, claim: Uuid) -> u64 {
        self.store
            .events()
            .iter()
            .filter(|recorded| {
                recorded.header.stream_id == claim
                    && matches!(
                        recorded.event,
                        DomainEvent::ClaimRecorded(_) | DomainEvent::ClaimReviewed(_)
                    )
            })
            .count() as u64
    }

    /// `who` reviews `claim` into `state` citing `cites`; the review's event id.
    async fn review_claim(&self, who: u128, claim: Uuid, state: &str, cites: &[Uuid]) -> Uuid {
        self.workbench(
            who,
            WorkbenchActionWire::ReviewClaim {
                claim_id: claim,
                version: self.claim_version(claim),
                condition: None,
                state: state.into(),
                evidence: self.citations(cites),
                result: "Checked again".into(),
                interprets: None,
            },
        )
        .await;
        self.last_event_id(claim)
    }

    /// The owner revises `material` in `topic_id`; the revision's event id.
    async fn revise_material_in(&self, topic_id: Uuid, material: Uuid, reason: &str) -> Uuid {
        self.revise_material_by(topic_id, OWNER, material, reason)
            .await
    }

    async fn revise_material_by(
        &self,
        topic_id: Uuid,
        who: u128,
        material: Uuid,
        reason: &str,
    ) -> Uuid {
        let version = self.material_version(material);
        self.workbench_in(
            topic_id,
            who,
            WorkbenchActionWire::ReviseMaterial {
                material_id: material,
                version,
                filename: "log.md".into(),
                body: format!("Revision {}", version + 1),
                reason: reason.into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await
        .expect("material revision");
        self.last_event_id(material)
    }

    async fn revise_material(&self, material: Uuid, reason: &str) -> Uuid {
        self.revise_material_in(self.topic, material, reason).await
    }

    async fn withdraw(&self, material: Uuid, reason: &str) -> Uuid {
        self.workbench(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: material,
                reason: reason.into(),
            },
        )
        .await;
        self.last_event_id(material)
    }

    async fn access_lost(&self, who: u128, material: Uuid, reason: &str) -> Uuid {
        self.workbench(
            who,
            WorkbenchActionWire::ReportMaterialAccessLost {
                material_id: material,
                reason: reason.into(),
            },
        )
        .await;
        self.last_event_id(material)
    }

    async fn raise(&self, who: u128, claim: Uuid, reason: &str) -> Uuid {
        self.workbench(
            who,
            WorkbenchActionWire::RaiseObjection {
                claim_id: claim,
                version: self.claim_version(claim),
                cited_evidence: None,
                reason: reason.into(),
            },
        )
        .await
    }

    /// The owner resolves `objection` on `claim` as Unresolved or Rejected.
    async fn resolve(&self, objection: Uuid, claim: Uuid, status: &str, known: Option<&str>) {
        self.workbench(
            OWNER,
            WorkbenchActionWire::ResolveObjection {
                objection_id: objection,
                version: self.stream_count(objection),
                claim_version: self.claim_version(claim),
                status: status.into(),
                known_reason: known.map(Into::into),
                state: UNCERTAINTY.into(),
                evidence: Vec::new(),
                condition: None,
                result: String::new(),
            },
        )
        .await;
    }

    /// The owner accepts `objection` and corrects `claim` into `state`, citing
    /// the Topic members material; the correcting review's event id.
    async fn accept(
        &self,
        objection: Uuid,
        claim: Uuid,
        state: &str,
        result: &str,
        known: &str,
    ) -> Uuid {
        self.workbench(
            OWNER,
            WorkbenchActionWire::ResolveObjection {
                objection_id: objection,
                version: self.stream_count(objection),
                claim_version: self.claim_version(claim),
                status: "Accepted".into(),
                known_reason: Some(known.into()),
                state: state.into(),
                evidence: self.citations(&[self.material]),
                condition: None,
                result: result.into(),
            },
        )
        .await;
        self.last_event_id(claim)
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
                    answer: SECRET_ANSWER.into(),
                    meaning_unclear: false,
                }],
                reason: SECRET_ALIGNMENT.into(),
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

    fn wording_version(&self) -> u64 {
        let decision = decision_stream_id(self.topic);
        self.store
            .events()
            .iter()
            .filter(|recorded| {
                recorded.header.stream_id == decision
                    && matches!(
                        recorded.event,
                        DomainEvent::DecisionProposed(_) | DomainEvent::DecisionRevised(_)
                    )
            })
            .count() as u64
    }

    fn official_version(&self) -> u64 {
        self.store
            .events()
            .iter()
            .filter(|recorded| {
                recorded.header.stream_id == official_stream_id(self.topic)
                    && matches!(recorded.event, DomainEvent::DecisionOfficialized(_))
            })
            .count() as u64
    }

    /// A proposes the decision wording linked to `premises`.
    async fn propose(&self, premises: Vec<Uuid>) {
        let action = AgreementActionWire::ProposeDecision {
            topic_version: self.version().await,
            wording: WORDING.into(),
            conditions: String::new(),
            uncertainty: String::new(),
            premises,
        };
        self.agreement(A, action).await;
    }

    /// A revises the current wording, keeping `premises`.
    async fn revise_decision(&self, premises: Vec<Uuid>) {
        let wording_version = self.wording_version();
        let action = AgreementActionWire::ReviseDecision {
            topic_version: self.version().await,
            wording_version,
            wording: format!("{WORDING} v{}", wording_version + 1),
            conditions: String::new(),
            uncertainty: String::new(),
            reason: "Scope changed".into(),
            premises,
        };
        self.agreement(A, action).await;
    }

    /// A statement on the current wording at the current topic version.
    async fn state(&self, who: u128, position: &str) {
        let action = AgreementActionWire::RecordDecisionStatement {
            topic_version: self.version().await,
            wording_version: self.wording_version(),
            position: position.into(),
            reason: SECRET_STATEMENT.into(),
            audience: "Holder".into(),
        };
        self.agreement(who, action).await;
    }

    /// `who` checks their understanding and agrees, both at the current version.
    async fn agree(&self, who: u128) {
        self.align(who).await;
        self.state(who, "Agree").await;
    }

    /// B officializes the current wording at the current topic version.
    async fn officialize(&self) {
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
                wording_version: self.wording_version(),
            },
        )
        .await
        .expect("officialize");
    }

    /// Both related members check, agree and B officializes.
    async fn agree_and_officialize(&self) {
        for member in [A, B] {
            self.agree(member).await;
        }
        self.officialize().await;
    }

    fn execution_ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    /// `who` registers an execution linked to the current official version.
    async fn register(&self, who: u128, assignee: &str, reversibility: Reversibility) -> u64 {
        register_execution(
            &self.execution_ports(),
            &human(who),
            RegisterExecutionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                official_version: self.official_version(),
                name: NAME.into(),
                description: "Roll out to two teams".into(),
                assignee: assignee.into(),
                reversibility,
            },
        )
        .await
        .expect("register execution")
        .number
    }

    async fn execution_version(&self, number: u64) -> u64 {
        fold_executions(&self.snapshot().await)
            .unwrap()
            .get(number)
            .map_or(0, |record| record.version)
    }

    async fn judge(&self, who: u128, number: u64, judgment: ExecutionJudgment) {
        state_execution_judgment(
            &self.execution_ports(),
            &human(who),
            StateExecutionJudgmentRequest {
                topic_id: self.topic,
                command_id: self.command(),
                number,
                version: self.execution_version(number).await,
                judgment,
                reason: "Vendor contract unsigned".into(),
                conditions: (judgment != Stop).then(|| "Two teams only".into()),
                review_condition: "When the contract is signed".into(),
            },
        )
        .await
        .expect("judgment");
    }

    async fn complete(&self, who: u128, number: u64) {
        record_execution_progress(
            &self.execution_ports(),
            &human(who),
            RecordExecutionProgressRequest {
                topic_id: self.topic,
                command_id: self.command(),
                number,
                version: self.execution_version(number).await,
                note: "Both teams onboarded".into(),
                completes: true,
            },
        )
        .await
        .expect("completion");
    }

    /// The S-02 execution records of `numbers`, mapped to the S-09 fields.
    async fn execution_wires(&self, numbers: &[u64]) -> Vec<ImpactExecutionWire> {
        let read = ExecutionService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(C), self.topic)
        .await
        .expect("executions")
        .0;
        numbers
            .iter()
            .map(|number| {
                let execution = read
                    .executions
                    .iter()
                    .find(|execution| execution.number == *number)
                    .expect("execution");
                ImpactExecutionWire {
                    number: execution.number,
                    name: execution.name.clone(),
                    assignee: execution.assignee.clone(),
                    state: execution.state,
                    reversibility: execution.reversibility,
                    treated_as_irreversible: execution.treated_as_irreversible,
                    round_status: execution.round_status,
                    held: execution.held.first().map(|held| held.judgment),
                    completed: execution.completed,
                    judgment_request: execution.judgment_request,
                }
            })
            .collect()
    }

    async fn propose_invariant(&self, statement: &str) -> Uuid {
        self.workbench(
            OWNER,
            WorkbenchActionWire::ProposeInvariant {
                statement: statement.into(),
                source: "Audit policy".into(),
                applicability: "Every release".into(),
            },
        )
        .await
    }

    fn invariant_version(&self, invariant: Uuid) -> u64 {
        1 + self
            .store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(&recorded.event, DomainEvent::TopicInvariantRevised(event)
                    if event.invariant_id == invariant)
            })
            .count() as u64
    }

    /// The owner revises `invariant`; the revision's event id.
    async fn revise_invariant(&self, invariant: Uuid, statement: &str, reason: &str) -> Uuid {
        self.workbench(
            OWNER,
            WorkbenchActionWire::ReviseInvariant {
                invariant_id: invariant,
                version: self.invariant_version(invariant),
                statement: statement.into(),
                source: "Audit policy".into(),
                applicability: "Every release".into(),
                reason: reason.into(),
            },
        )
        .await;
        self.store
            .events()
            .iter()
            .rev()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::TopicInvariantRevised(event) if event.invariant_id == invariant => {
                    Some(recorded.header.event_id)
                }
                _ => None,
            })
            .expect("invariant revision")
    }

    /// An imported artifact (version 1) whose private title and body never
    /// reach the impact review.
    async fn import_artifact(&self, artifact: Uuid) {
        let hash = Hash::from_bytes([7; 32]);
        self.inject(vec![(
            artifact,
            self.ids_event(),
            DomainEvent::ArtifactImported(ArtifactImported {
                artifact_id: artifact,
                content_hash: hash,
                markdown_body: "SECRET_ARTIFACT_BODY".into(),
                metadata: BTreeMap::new(),
                source_ref: SourceRef {
                    kind: SourceKind::LocalFile,
                    uri: "/SECRET_ARTIFACT_PATH".into(),
                    content_hash: hash,
                },
                span_anchors: Vec::new(),
                title: Some("SECRET_ARTIFACT_TITLE".into()),
                version_number: 1,
            }),
        )])
        .await;
    }

    async fn link_artifact(&self, artifact: Uuid, invariant_ids: Vec<Uuid>) {
        handle_link_artifact(
            &ArtifactLinkPorts {
                commit: self.store.as_ref(),
                reader: self.store.as_ref(),
                reads: self.store.as_ref(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(OWNER),
            ArtifactLinkRequest {
                command_id: self.command(),
                artifact_id: artifact,
                artifact_version: 1,
                topic_id: self.topic,
                invariant_ids,
            },
        )
        .await
        .expect("artifact link");
    }

    fn ids_event(&self) -> Uuid {
        ideapot_application::IdPort::next_event_id(&self.ids)
    }

    /// Commits raw events with their given event ids on the current heads.
    async fn inject(&self, events: Vec<(Uuid, Uuid, DomainEvent)>) {
        self.inject_with_content(events, Vec::new()).await;
    }

    /// Commits raw events together with the bodies they reference.
    async fn inject_with_content(
        &self,
        events: Vec<(Uuid, Uuid, DomainEvent)>,
        content_writes: Vec<ContentWrite>,
    ) {
        commit_raw(
            self.store.as_ref(),
            self.command(),
            self.clock.now_micros(),
            events,
            content_writes,
        )
        .await;
    }

    /// An objection on `claim` raised by `who` with the given objection id,
    /// committed as the ledger records a raised objection.
    async fn raise_with_id(&self, objection_id: Uuid, who: u128, claim: Uuid, reason: &str) {
        let reference = ContentRef {
            content_id: Uuid::from_u128(objection_id.as_u128() ^ (0x5707_C0DE_u128 << 64)),
            version: 1,
        };
        self.inject_with_content(
            vec![(
                objection_id,
                self.ids_event(),
                DomainEvent::ObjectionRaised(ObjectionRaised {
                    schema_version: 1,
                    objection_id,
                    topic_id: self.topic,
                    claim_id: claim,
                    claim_version: self.claim_version(claim),
                    cited_evidence: None,
                    reason: reference.clone(),
                    raised_by: id(who),
                }),
            )],
            vec![ContentWrite {
                reference,
                body: reason.into(),
            }],
        )
        .await;
    }

    /// The content reference of execution `number`'s name: a body the impact
    /// read hydrates after every other body of a row.
    fn execution_name(&self, number: u64) -> ContentRef {
        self.store
            .events()
            .iter()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(event))
                    if event.topic_id == self.topic && event.number == number =>
                {
                    Some(event.name.clone())
                }
                _ => None,
            })
            .expect("registered execution")
    }

    /// A topic advance with `cause`, as a context-change carrier commits it;
    /// the carrier's event id.
    async fn inject_advance(
        &self,
        cause: Option<ChangeCause>,
        material: Option<(Uuid, u64)>,
    ) -> Uuid {
        let event_id = self.ids_event();
        self.inject(vec![(
            self.topic,
            event_id,
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: self.topic,
                material_id: material.map(|(material, _)| material),
                material_version: material.map(|(_, version)| version),
                cause,
                advanced_by: id(OWNER),
            }),
        )])
        .await;
        event_id
    }

    async fn revise_purpose(&self) {
        let version = 1 + self
            .store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(&recorded.event, DomainEvent::TopicPurposeRevised(event)
                    if event.topic_id == self.topic)
            })
            .count() as u64;
        self.workbench(
            OWNER,
            WorkbenchActionWire::RevisePurpose {
                purpose_version: version,
                purpose: format!("Decide the pilot, revision {version}"),
                reason: "Scope clarified".into(),
            },
        )
        .await;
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

    fn recorded_at(&self, event_id: Uuid) -> i64 {
        self.store
            .events()
            .iter()
            .find(|recorded| recorded.header.event_id == event_id)
            .expect("event")
            .header
            .recorded_at
    }

    /// The topic claims and the materials `viewer` may see: the only ids a
    /// read may carry.
    fn allowed_ids(&self, viewer: u128) -> BTreeSet<Uuid> {
        self.store
            .events()
            .iter()
            .filter_map(|recorded| match &recorded.event {
                DomainEvent::ClaimRecorded(event) if event.topic_id == self.topic => {
                    Some(event.claim_id)
                }
                DomainEvent::MaterialRegistered(event)
                    if event.topic_id == self.topic
                        && (event.audience == MaterialAudience::TopicMembers
                            || event.registered_by == id(viewer)) =>
                {
                    Some(event.material_id)
                }
                _ => None,
            })
            .collect()
    }

    /// Content references of private records no impact read may touch: every
    /// understanding check, statement reason and Only-me material title or
    /// body. Relation reasons are the participation scope's team record.
    fn private_refs(&self) -> BTreeSet<Uuid> {
        let mut refs = BTreeSet::new();
        for recorded in self.store.events() {
            match &recorded.event {
                DomainEvent::AlignmentRecorded(event) => {
                    refs.insert(event.reason.content_id);
                    refs.extend(
                        event
                            .answers
                            .iter()
                            .filter_map(|answer| answer.answer.as_ref().map(|r| r.content_id)),
                    );
                }
                DomainEvent::DecisionStatementRecorded(event) => {
                    refs.insert(event.reason.content_id);
                }
                DomainEvent::MaterialRegistered(event)
                    if event.audience != MaterialAudience::TopicMembers =>
                {
                    refs.insert(event.title.content_id);
                    refs.insert(event.body.content_id);
                }
                _ => {}
            }
        }
        refs
    }

    fn service(&self) -> ImpactReviewService {
        ImpactReviewService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    /// `viewer`'s S-09 read at the snapshot's authorization position, checked
    /// for private texts and identifiers on the way.
    async fn impact(&self, viewer: u128) -> ImpactReviewWire {
        let expected_position = self.snapshot().await.access.authorization_position;
        let (wire, position) = self
            .service()
            .read_reflected(id(viewer), self.topic)
            .await
            .expect("impact review");
        assert_eq!(position, expected_position, "viewer {viewer}");
        assert_eq!(wire.schema_version, 1);
        assert_eq!(wire.read_at_micros, self.clock.now_micros());
        let json = serde_json::to_string(&wire).expect("impact DTO");
        assert!(!json.contains("SECRET_"), "viewer {viewer}: {json}");
        assert!(
            uuids(&json).is_subset(&self.allowed_ids(viewer)),
            "viewer {viewer}: {json}"
        );
        // Newest first; the current decision state exactly when there are rows.
        assert!(wire
            .changes
            .windows(2)
            .all(|pair| pair[0].topic_version > pair[1].topic_version));
        assert_eq!(wire.current.is_some(), !wire.changes.is_empty());
        wire
    }
}

/// One port call of an impact read, in the order the service made it.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Op {
    Snapshot,
    Access,
    Listing,
    Get(ContentRef),
}

/// Holds the fetch of one content reference until the test releases it.
struct Gate {
    reference: ContentRef,
    reached: Mutex<Option<oneshot::Sender<()>>>,
    release: Mutex<Option<oneshot::Receiver<()>>>,
}

/// Delegates to the store and records every call the service makes, in order.
struct Recorder {
    store: Arc<MemoryCommitPort>,
    gate: Option<Gate>,
    ops: Mutex<Vec<Op>>,
}

impl Recorder {
    fn new(f: &Fixture) -> Arc<Self> {
        Arc::new(Self {
            store: f.store.clone(),
            gate: None,
            ops: Mutex::new(Vec::new()),
        })
    }

    /// A recorder suspending the fetch of `reference`: the receiver fires
    /// when the fetch is reached, the sender lets it continue.
    fn gated(
        f: &Fixture,
        reference: ContentRef,
    ) -> (Arc<Self>, oneshot::Receiver<()>, oneshot::Sender<()>) {
        let (reached, on_reached) = oneshot::channel();
        let (release, on_release) = oneshot::channel();
        let recorder = Arc::new(Self {
            store: f.store.clone(),
            gate: Some(Gate {
                reference,
                reached: Mutex::new(Some(reached)),
                release: Mutex::new(Some(on_release)),
            }),
            ops: Mutex::new(Vec::new()),
        });
        (recorder, on_reached, release)
    }

    fn service(self: &Arc<Self>, f: &Fixture) -> ImpactReviewService {
        ImpactReviewService::new(self.clone(), self.clone(), self.clone(), f.clock.clone())
    }

    fn record(&self, op: Op) {
        self.ops.lock().unwrap().push(op);
    }

    fn ops(&self) -> Vec<Op> {
        self.ops.lock().unwrap().clone()
    }

    /// (workbench snapshots, topic access snapshots, access listings).
    fn reads(&self) -> (usize, usize, usize) {
        let ops = self.ops();
        let count = |wanted: &Op| ops.iter().filter(|op| *op == wanted).count();
        (
            count(&Op::Snapshot),
            count(&Op::Access),
            count(&Op::Listing),
        )
    }

    fn gets(&self) -> Vec<ContentRef> {
        self.ops()
            .into_iter()
            .filter_map(|op| match op {
                Op::Get(reference) => Some(reference),
                _ => None,
            })
            .collect()
    }

    /// The snapshot comes first and the single access re-check follows every
    /// content fetch: nothing is hydrated after authorization is confirmed.
    fn assert_access_follows_every_fetch(&self) {
        let ops = self.ops();
        assert_eq!(ops.first(), Some(&Op::Snapshot), "{ops:?}");
        let access = ops
            .iter()
            .rposition(|op| *op == Op::Access)
            .expect("an access re-check");
        assert_eq!(
            access,
            ops.len() - 1,
            "the re-check is the last call: {ops:?}"
        );
        assert!(
            ops[..access].iter().all(|op| *op != Op::Access),
            "a single access re-check: {ops:?}"
        );
    }
}

#[async_trait]
impl WorkbenchReadPort for Recorder {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        self.record(Op::Snapshot);
        self.store.workbench_snapshot(topic_id).await
    }
}

#[async_trait]
impl AccessReadPort for Recorder {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.record(Op::Access);
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.record(Op::Listing);
        self.store.topic_access_snapshots(principal).await
    }
}

#[async_trait]
impl ContentStorePort for Recorder {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.record(Op::Get(reference.clone()));
        if let Some(gate) = self
            .gate
            .as_ref()
            .filter(|gate| &gate.reference == reference)
        {
            let release = gate.release.lock().unwrap().take();
            if let Some(release) = release {
                let reached = gate.reached.lock().unwrap().take();
                if let Some(reached) = reached {
                    let _ = reached.send(());
                }
                release.await.expect("the test releases the held fetch");
            }
        }
        self.store.get(reference).await
    }

    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.store.attachment(material_id, version).await
    }

    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        self.store.reserve_attachment(reservation).await
    }

    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.store
            .claim_expired_reservations(now_micros, limit)
            .await
    }

    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        self.store.finish_reclaim(key).await
    }

    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.store.reservation(key).await
    }
}

#[tokio::test]
async fn a_material_revision_lists_its_cause_and_everything_it_reaches() {
    let f = Fixture::new().await;
    let x = f.record_claim(X_TEXT, VERIFIED, None, &[f.material]).await;
    let y = f.record_claim(Y_TEXT, UNCERTAINTY, None, &[]).await;
    let z = f
        .record_claim(Z_TEXT, UNCERTAINTY, None, &[f.material])
        .await;
    // Z stops citing the material before it changes: not affected.
    f.review_claim(B, z, UNCERTAINTY, &[]).await;
    f.raise(C, x, OBJECTION).await;
    f.raise(A, y, "Lunch is at one").await;
    f.propose(Vec::new()).await;
    f.agree_and_officialize().await;
    let t0 = f.version().await;
    let number = f.register(A, "zara", Reversibility::Irreversible).await;
    assert_eq!(
        f.version().await,
        t0,
        "registration does not advance the topic"
    );

    // Nothing with a recorded cause yet: no rows and no decision state.
    for viewer in VIEWERS {
        let empty = f.impact(viewer).await;
        assert_eq!(empty.topic_version, t0);
        assert!(empty.changes.is_empty());
        assert_eq!(empty.current, None);
    }

    f.clock.set_time(NOW_MS + 60_000);
    let source = f.revise_material(f.material, "Second team dropped").await;
    let t = t0 + 1;
    assert_eq!(f.version().await, t);
    // Both checked members' alignments carry the same cause: still one row.
    let carriers = f
        .store
        .events()
        .iter()
        .filter(|recorded| {
            matches!(&recorded.event, DomainEvent::AlignmentInvalidated(event)
                if event.cause.as_ref().is_some_and(|cause| cause.event_id == source))
        })
        .count();
    assert_eq!(carriers, 2);
    // A claim citing the new version afterwards is not affected by this change.
    f.record_claim(W_TEXT, VERIFIED, None, &[f.material]).await;

    let expected = ImpactChangeWire {
        kinds: vec![MaterialRevised],
        causes: vec![revised(MATERIAL, 1)],
        reason: Some("Second team dropped".into()),
        changed_by: Some("owner".into()),
        material_id: Some(f.material),
        claims: vec![claim(x, X_TEXT, VERIFIED, None, CitesSource, ReviewNeeded)],
        objections: vec![ImpactObjectionWire {
            claim_id: x,
            claim: X_TEXT.into(),
            raised_by: "yuna".into(),
            reason: OBJECTION.into(),
            status: ImpactObjectionStatusWire::Reviewing,
            resolution: None,
            made_this_change: false,
        }],
        decision: Some(undetermined(agreement(
            1,
            t0,
            Agreement,
            2,
            2,
            &["mina", "zara"],
        ))),
        official: Some(reconsidered(official(1, 1, t0, None, false), 1, true)),
        // The opening halted the irreversible execution in the cause's batch.
        executions: vec![ImpactExecutionWire {
            number,
            name: NAME.into(),
            assignee: "zara".into(),
            state: ExecutionStateWire::Halted,
            reversibility: ReversibilityWire::Irreversible,
            treated_as_irreversible: true,
            round_status: RoundStatusWire::NotStated,
            held: None,
            completed: false,
            judgment_request: Some(ExecutionJudgmentRequestWire {
                reconsideration: 1,
                official_version: 1,
                effect: JudgmentRequestEffectWire::Halted,
                topic_version: t,
                requested_at_micros: f.recorded_at(source),
                reconsideration_open: true,
            }),
        }],
        people: vec![
            person("mina", false, true, &[]),
            person("owner", true, false, &[]),
            person("zara", false, true, &[number]),
        ],
        ..row(t, f.recorded_at(source))
    };
    assert_eq!(expected.executions, f.execution_wires(&[number]).await);
    let current = ImpactCurrentWire {
        agreement: Some(agreement(1, t, NoAgreement, 2, 0, &[])),
        official: Some(ImpactOfficialRecordWire {
            official_version: 1,
            wording_version: 1,
            topic_version: t0,
        }),
    };
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        assert_eq!(read.topic_version, t);
        let mine = if matches!(viewer, A | B) {
            checked(t0, None)
        } else {
            None
        };
        assert_eq!(
            read.changes,
            [ImpactChangeWire {
                my_understanding: mine,
                ..expected.clone()
            }],
            "viewer {viewer}"
        );
        assert_eq!(read.current, Some(current.clone()), "viewer {viewer}");
        // The change opened reconsideration 1 of official version 1.
        let [opened] = read.reconsiderations.as_slice() else {
            panic!("one reconsideration for viewer {viewer}");
        };
        assert_eq!(
            (
                opened.reconsideration,
                opened.official_version,
                opened.agreed_topic_version,
                opened.opened_topic_version,
                opened.status,
                opened.causes.len(),
                opened.causes[0].opened,
                opened.causes[0].topic_version,
            ),
            (1, 1, t0, t, ReconsiderationStatusWire::Open, 1, true, t),
            "viewer {viewer}"
        );
        assert_eq!(opened.viewer_may_confirm, matches!(viewer, A | B));
    }

    // The application model keeps the source identity for reconsideration.
    let (review, position) = f
        .service()
        .impact_review(id(A), f.topic)
        .await
        .expect("impact model");
    assert_eq!(position, f.snapshot().await.access.authorization_position);
    assert_eq!(review.topic_id, f.topic);
    assert_eq!(review.topic_version, t);
    assert_eq!(review.changes.len(), 1);
    assert_eq!(review.changes[0].source_event_id, source);
    assert_eq!(review.changes[0].topic_versions, [t]);
    assert_eq!(
        review.changes[0].causes,
        [ChangeCause {
            kind: ChangeCauseKind::MaterialRevised,
            target: ChangeTarget::Material { id: f.material },
            event_id: source,
        }]
    );

    // A review of the citing claim after the change: reviewed since.
    f.review_claim(B, x, VERIFIED, &[f.material]).await;
    assert_eq!(
        f.impact(C).await.changes[0].claims,
        [claim(x, X_TEXT, VERIFIED, None, CitesSource, ReviewedSince)]
    );

    // The members agree again: the new agreement is on top, the row keeps
    // the past agreement, and the checked members see their new check.
    for member in [A, B] {
        f.agree(member).await;
    }
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        assert_eq!(
            read.current.as_ref().unwrap().agreement,
            Some(agreement(1, t, Agreement, 2, 2, &["mina", "zara"]))
        );
        let change = &read.changes[0];
        assert_eq!(change.decision, expected.decision, "viewer {viewer}");
        assert_eq!(
            change.my_understanding,
            if matches!(viewer, A | B) {
                checked(t0, Some(t))
            } else {
                None
            },
            "viewer {viewer}"
        );
    }
}

#[tokio::test]
async fn withdrawal_and_a_lost_original_location_read_like_a_revision() {
    let f = Fixture::new().await;
    let contract = f
        .register_material(OWNER, "Vendor contract", "Topic members")
        .await;
    let x = f.record_claim(X_TEXT, VERIFIED, None, &[contract]).await;
    let y = f.record_claim(Y_TEXT, VERIFIED, None, &[f.material]).await;
    let t0 = f.version().await;
    f.clock.set_time(NOW_MS + 1_000);
    let withdrawn = f.withdraw(contract, "Contract cancelled").await;
    f.clock.set_time(NOW_MS + 2_000);
    let lost = f.access_lost(C, f.material, "The share link expired").await;
    assert_eq!(f.version().await, t0 + 2);
    let rows = [
        ImpactChangeWire {
            kinds: vec![MaterialAccessLost],
            causes: vec![format!(
                "“{MATERIAL}” has an unavailable original location."
            )],
            reason: Some("The share link expired".into()),
            changed_by: Some("yuna".into()),
            material_id: Some(f.material),
            claims: vec![claim(y, Y_TEXT, VERIFIED, None, CitesSource, ReviewNeeded)],
            ..row(t0 + 2, f.recorded_at(lost))
        },
        ImpactChangeWire {
            kinds: vec![MaterialWithdrawn],
            causes: vec!["“Vendor contract” was withdrawn.".into()],
            reason: Some("Contract cancelled".into()),
            changed_by: Some("owner".into()),
            material_id: Some(contract),
            claims: vec![claim(x, X_TEXT, VERIFIED, None, CitesSource, ReviewNeeded)],
            ..row(t0 + 1, f.recorded_at(withdrawn))
        },
    ];
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        // Without a decision there is no decision, official or execution part,
        // and the affected people are the related members only.
        assert_eq!(read.changes, rows, "viewer {viewer}");
        assert_eq!(
            read.current,
            Some(ImpactCurrentWire {
                agreement: None,
                official: None,
            })
        );
    }
}

#[tokio::test]
async fn a_revised_material_whose_text_is_asked_to_be_deleted_is_not_described_by_title() {
    let f = Fixture::new().await;
    f.record_claim(Y_TEXT, VERIFIED, None, &[f.material]).await;
    f.revise_material(f.material, "Rewritten").await;
    for viewer in VIEWERS {
        let causes = serde_json::to_string(&f.impact(viewer).await.changes).unwrap();
        assert!(causes.contains(&revised(MATERIAL, 1)), "{causes}");
    }
    f.inject(vec![(
        f.material,
        Uuid::from_u128(0xDE1E_7E00_0001),
        DomainEvent::MaterialDeletionRequested(ideapot_domain::source::MaterialDeletionRequested {
            schema_version: 1,
            topic_id: f.topic,
            material_id: f.material,
            material_version: 2,
            requested_by: id(OWNER),
        }),
    )])
    .await;
    for viewer in VIEWERS {
        let changes = serde_json::to_string(&f.impact(viewer).await.changes).unwrap();
        assert!(!changes.contains(MATERIAL), "viewer {viewer}: {changes}");
    }
}

#[tokio::test]
async fn an_accepted_correction_lists_the_corrected_claim_its_dependents_and_their_objections() {
    let f = Fixture::new().await;
    let b = f
        .record_claim(P_TEXT, CONDITIONAL, Some(P_CONDITION), &[f.material])
        .await;
    let c = f
        .record_claim("Decision log is complete", UNCERTAINTY, None, &[])
        .await;
    f.depends_on(c, b).await;
    let accepted = f.raise(C, b, "Slack threads hold decisions").await;
    let unresolved = f.raise(A, c, "Half the log is missing").await;
    f.resolve(unresolved, c, "Unresolved", Some("Needs the audit"))
        .await;
    let rejected = f.raise(C, c, "The log is never read").await;
    f.resolve(rejected, c, "Rejected", None).await;
    let t0 = f.version().await;
    f.clock.set_time(NOW_MS + 5_000);
    let source = f
        .accept(
            accepted,
            b,
            UNCERTAINTY,
            "Audit found Slack decisions",
            "Slack threads confirmed",
        )
        .await;
    let t = t0 + 1;
    assert_eq!(f.version().await, t);
    // Relations and objections after the change.
    let d = f
        .record_claim("Weekly summaries suffice", UNCERTAINTY, None, &[])
        .await;
    f.depends_on(d, b).await;
    f.raise(A, d, "Nobody writes them").await;
    f.raise(A, b, "Some decisions are verbal").await;

    let objection = |claim_id: Uuid,
                     claim: &str,
                     raised_by: &str,
                     reason: &str,
                     status: ImpactObjectionStatusWire,
                     resolution: Option<(ImpactObjectionStatusWire, Option<&str>)>,
                     made_this_change: bool| ImpactObjectionWire {
        claim_id,
        claim: claim.into(),
        raised_by: raised_by.into(),
        reason: reason.into(),
        status,
        resolution: resolution.map(|(status, reason)| ImpactResolutionWire {
            status,
            resolved_by: "owner".into(),
            reason: reason.map(Into::into),
        }),
        made_this_change,
    };
    use ImpactObjectionStatusWire::{Accepted, Rejected, Reviewing, Unresolved};
    let expected = ImpactChangeWire {
        kinds: vec![ClaimCorrected],
        causes: vec![format!(
            "“{P_TEXT}” was corrected after an objection: Conditional assumption → Uncertainty."
        )],
        reason: Some("Audit found Slack decisions".into()),
        changed_by: Some("owner".into()),
        claims: vec![
            claim(
                b,
                P_TEXT,
                UNCERTAINTY,
                Some(CONDITIONAL),
                Corrected,
                NotApplicable,
            ),
            claim(
                c,
                "Decision log is complete",
                UNCERTAINTY,
                None,
                DependsOnCorrected,
                ReviewNeeded,
            ),
        ],
        objections: vec![
            objection(
                b,
                P_TEXT,
                "yuna",
                "Slack threads hold decisions",
                Accepted,
                Some((Accepted, Some("Slack threads confirmed"))),
                true,
            ),
            objection(
                c,
                "Decision log is complete",
                "zara",
                "Half the log is missing",
                Unresolved,
                Some((Unresolved, Some("Needs the audit"))),
                false,
            ),
            objection(
                c,
                "Decision log is complete",
                "yuna",
                "The log is never read",
                Rejected,
                Some((Rejected, None)),
                false,
            ),
            objection(
                b,
                P_TEXT,
                "zara",
                "Some decisions are verbal",
                Reviewing,
                None,
                false,
            ),
        ],
        ..row(t, f.recorded_at(source))
    };
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        assert_eq!(
            read.changes.as_slice(),
            std::slice::from_ref(&expected),
            "viewer {viewer}"
        );
    }
    let (review, _) = f.service().impact_review(id(C), f.topic).await.unwrap();
    assert_eq!(review.changes[0].source_event_id, source);
    assert_eq!(
        review.changes[0].causes,
        [ChangeCause {
            kind: ChangeCauseKind::ClaimCorrected,
            target: ChangeTarget::Claim { id: b },
            event_id: source,
        }]
    );

    // The dependent claim is reviewed right after the change: reviewed since.
    f.review_claim(B, c, IF_PREMISE, &[]).await;
    assert_eq!(
        f.impact(A).await.changes[0].claims[1],
        claim(
            c,
            "Decision log is complete",
            IF_PREMISE,
            None,
            DependsOnCorrected,
            ReviewedSince,
        )
    );
}

#[tokio::test]
async fn an_invariant_revision_lists_only_the_artifacts_it_marked_by_link_order() {
    let f = Fixture::new().await;
    let audit = f.propose_invariant("Keep an audit trail").await;
    let review = f.propose_invariant("Keep a human review").await;
    let first = id(0x5707_A271_0001);
    let second = id(0x5707_A271_0002);
    f.import_artifact(first).await;
    f.import_artifact(second).await;
    // `first` is linked first (to the review invariant), `second` next; a
    // later link of `first` keeps its number.
    f.link_artifact(first, vec![review]).await;
    f.link_artifact(second, vec![audit]).await;
    f.link_artifact(first, vec![audit]).await;
    let t0 = f.version().await;
    f.clock.set_time(NOW_MS + 7_000);
    let audit_source = f
        .revise_invariant(audit, "Keep an audit trail, signed", "Auditors asked")
        .await;
    f.clock.set_time(NOW_MS + 8_000);
    let review_source = f
        .revise_invariant(
            review,
            "Keep two human reviews",
            "One review missed a defect",
        )
        .await;
    assert_eq!(f.version().await, t0 + 2);
    let rows = [
        ImpactChangeWire {
            kinds: vec![InvariantRevised],
            causes: vec!["Invariant “Keep two human reviews” was revised to v2.".into()],
            reason: Some("One review missed a defect".into()),
            changed_by: Some("owner".into()),
            artifacts: vec![ImpactArtifactWire {
                number: 1,
                artifact_version: 1,
            }],
            ..row(t0 + 2, f.recorded_at(review_source))
        },
        ImpactChangeWire {
            kinds: vec![InvariantRevised],
            causes: vec!["Invariant “Keep an audit trail, signed” was revised to v2.".into()],
            reason: Some("Auditors asked".into()),
            changed_by: Some("owner".into()),
            artifacts: vec![
                ImpactArtifactWire {
                    number: 1,
                    artifact_version: 1,
                },
                ImpactArtifactWire {
                    number: 2,
                    artifact_version: 1,
                },
            ],
            ..row(t0 + 1, f.recorded_at(audit_source))
        },
    ];
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        assert_eq!(read.changes, rows, "viewer {viewer}");
        let json = serde_json::to_string(&read).unwrap();
        for artifact in [first, second] {
            assert!(!json.contains(&artifact.to_string()));
        }
    }
    let (model, _) = f.service().impact_review(id(A), f.topic).await.unwrap();
    assert_eq!(
        model.changes[1].causes,
        [ChangeCause {
            kind: ChangeCauseKind::InvariantRevised,
            target: ChangeTarget::Invariant { id: audit },
            event_id: audit_source,
        }]
    );
}

#[tokio::test]
async fn a_premise_chain_change_is_determined_for_the_decision_and_its_official_version() {
    let f = Fixture::new().await;
    let p = f
        .record_claim(P_TEXT, CONDITIONAL, Some(P_CONDITION), &[])
        .await;
    let q = f.record_claim(Q_TEXT, UNCERTAINTY, None, &[]).await;
    f.depends_on(p, q).await;
    f.propose(vec![p]).await;
    f.agree_and_officialize().await;
    let t0 = f.version().await;
    let number = f.register(A, "mina", Reversibility::Reversible).await;
    f.clock.set_time(NOW_MS + 3_000);
    let source = f.review_claim(B, q, IF_PREMISE, &[]).await;
    let t = t0 + 1;
    assert_eq!(f.version().await, t);
    let text = format!(
        "Premise changed — review needed: “{Q_TEXT}”, on which decision premise “{P_TEXT}” depends, changed from Uncertainty to If premise at Topic v{t}."
    );
    let before = agreement(1, t0, Agreement, 2, 2, &["mina", "zara"]);
    let expected = ImpactChangeWire {
        kinds: vec![PremiseChanged],
        causes: vec![text.clone()],
        changed_by: Some("mina".into()),
        claims: vec![
            claim(p, P_TEXT, CONDITIONAL, None, Premise, ReviewNeeded),
            claim(q, Q_TEXT, IF_PREMISE, None, PremiseChain, ReviewNeeded),
        ],
        decision: Some(ImpactDecisionWire {
            wording_version: 1,
            determined: true,
            premise_changes: vec![text.clone()],
            chain: vec![P_TEXT.into(), Q_TEXT.into()],
            before: before.clone(),
        }),
        official: Some(reconsidered(official(1, 1, t0, None, true), 1, true)),
        // A reversible execution keeps its state and needs a judgment.
        executions: vec![ImpactExecutionWire {
            number,
            name: NAME.into(),
            assignee: "mina".into(),
            state: ExecutionStateWire::NotJudged,
            reversibility: ReversibilityWire::Reversible,
            treated_as_irreversible: false,
            round_status: RoundStatusWire::NotStated,
            held: None,
            completed: false,
            judgment_request: Some(ExecutionJudgmentRequestWire {
                reconsideration: 1,
                official_version: 1,
                effect: JudgmentRequestEffectWire::JudgmentNeeded,
                topic_version: t,
                requested_at_micros: f.recorded_at(source),
                reconsideration_open: true,
            }),
        }],
        people: vec![
            person("mina", false, true, &[number]),
            person("owner", true, false, &[]),
            person("zara", false, true, &[]),
        ],
        ..row(t, f.recorded_at(source))
    };
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        let mine = if matches!(viewer, A | B) {
            checked(t0, None)
        } else {
            None
        };
        assert_eq!(
            read.changes,
            [ImpactChangeWire {
                my_understanding: mine,
                ..expected.clone()
            }],
            "viewer {viewer}"
        );
    }
    let (model, _) = f.service().impact_review(id(OWNER), f.topic).await.unwrap();
    assert_eq!(
        model.changes[0].causes,
        [ChangeCause {
            kind: ChangeCauseKind::PremiseChanged,
            target: ChangeTarget::Decision {
                id: decision_stream_id(f.topic),
            },
            event_id: source,
        }]
    );

    // The premise itself changes next: a newer row on top, and the earlier
    // row shows the premise reviewed since, in its current state.
    let second = f.review_claim(B, p, UNCERTAINTY, &[]).await;
    let premise_text = format!(
        "Premise changed — review needed: decision premise “{P_TEXT}” changed from Conditional assumption to Uncertainty at Topic v{}.",
        t + 1
    );
    let read = f.impact(C).await;
    assert_eq!(
        read.changes[0],
        ImpactChangeWire {
            kinds: vec![PremiseChanged],
            causes: vec![premise_text.clone()],
            changed_by: Some("mina".into()),
            claims: vec![claim(p, P_TEXT, UNCERTAINTY, None, Premise, ReviewNeeded)],
            decision: Some(ImpactDecisionWire {
                wording_version: 1,
                determined: true,
                premise_changes: vec![premise_text],
                chain: vec![P_TEXT.into()],
                before: agreement(1, t, NoAgreement, 2, 0, &[]),
            }),
            official: Some(reconsidered(official(1, 1, t0, None, true), 1, false)),
            executions: expected.executions.clone(),
            people: expected.people.clone(),
            ..row(t + 1, f.recorded_at(second))
        }
    );
    assert_eq!(
        read.changes[1].claims,
        [
            claim(p, P_TEXT, UNCERTAINTY, None, Premise, ReviewedSince),
            claim(q, Q_TEXT, IF_PREMISE, None, PremiseChain, ReviewNeeded),
        ]
    );
    assert_eq!(read.changes[1].decision, expected.decision);
}

#[tokio::test]
async fn a_direct_and_a_premise_cause_of_one_source_are_one_row() {
    let f = Fixture::new().await;
    let p = f
        .record_claim(P_TEXT, CONDITIONAL, Some(P_CONDITION), &[f.material])
        .await;
    f.propose(vec![p]).await;
    f.agree_and_officialize().await;
    let t0 = f.version().await;
    f.clock.set_time(NOW_MS + 4_000);
    let source = f.revise_material(f.material, "Added day two").await;
    let (t, t2) = (t0 + 1, t0 + 2);
    assert_eq!(f.version().await, t2, "a direct and a premise advance");
    let premise_text = format!(
        "Premise changed — review needed: “{MATERIAL}” changed from v1 to v2 at Topic v{t2}; it is cited by decision premise “{P_TEXT}”."
    );
    let expected = ImpactChangeWire {
        topic_versions: vec![t, t2],
        kinds: vec![MaterialRevised, PremiseChanged],
        causes: vec![revised(MATERIAL, 1), premise_text.clone()],
        reason: Some("Added day two".into()),
        changed_by: Some("owner".into()),
        material_id: Some(f.material),
        // The direct cause comes first, so the premise keeps its first role.
        claims: vec![claim(
            p,
            P_TEXT,
            CONDITIONAL,
            None,
            CitesSource,
            ReviewNeeded,
        )],
        decision: Some(ImpactDecisionWire {
            wording_version: 1,
            determined: true,
            premise_changes: vec![premise_text],
            chain: vec![P_TEXT.into()],
            before: agreement(1, t0, Agreement, 2, 2, &["mina", "zara"]),
        }),
        official: Some(reconsidered(official(1, 1, t0, None, true), 1, true)),
        ..row(t, f.recorded_at(source))
    };
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        let mine = if matches!(viewer, A | B) {
            checked(t0, None)
        } else {
            None
        };
        assert_eq!(
            read.changes,
            [ImpactChangeWire {
                my_understanding: mine,
                ..expected.clone()
            }],
            "viewer {viewer}"
        );
    }
    let (model, _) = f.service().impact_review(id(B), f.topic).await.unwrap();
    assert_eq!(model.changes.len(), 1);
    assert_eq!(model.changes[0].source_event_id, source);
    assert_eq!(model.changes[0].topic_versions, [t, t2]);
    assert_eq!(
        model.changes[0].causes,
        [
            ChangeCause {
                kind: ChangeCauseKind::MaterialRevised,
                target: ChangeTarget::Material { id: f.material },
                event_id: source,
            },
            ChangeCause {
                kind: ChangeCauseKind::PremiseChanged,
                target: ChangeTarget::Decision {
                    id: decision_stream_id(f.topic),
                },
                event_id: source,
            },
        ]
    );
    // A check again at the last version of the row counts as checked again.
    f.align(A).await;
    assert_eq!(
        f.impact(A).await.changes[0].my_understanding,
        checked(t0, Some(t2))
    );
}

#[tokio::test]
async fn changes_without_a_recorded_cause_and_legacy_advances_make_no_row() {
    let f = Fixture::new().await;
    f.store.set_handle(id(5), "lee");
    let start = f.version().await;
    f.revise_purpose().await;
    f.understand(
        B,
        UnderstandingActionWire::PoseKeyQuestion {
            question: "Who reads the log?".into(),
        },
    )
    .await;
    f.relate(C).await;
    f.propose_invariant("Keep an audit trail").await;
    // A legacy advance: a material change recorded before causes existed.
    f.inject_advance(None, Some((f.material, 1))).await;
    assert!(f.version().await > start);
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        assert_eq!(read.topic_version, f.version().await);
        assert!(read.changes.is_empty(), "viewer {viewer}");
        assert_eq!(read.current, None);
    }

    // One caused change: one row; later uncaused changes add no row but the
    // current decision state follows the topic.
    f.propose(Vec::new()).await;
    let source = f.revise_material(f.material, "Second team dropped").await;
    let t = f.version().await;
    f.revise_purpose().await;
    f.member(5, MembershipAction::Admit).await;
    let now = f.version().await;
    assert!(now > t);
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        assert_eq!(read.changes.len(), 1, "viewer {viewer}");
        assert_eq!(read.changes[0].topic_version, t);
        assert_eq!(read.changes[0].recorded_at_micros, f.recorded_at(source));
        assert_eq!(
            read.current,
            Some(ImpactCurrentWire {
                agreement: Some(agreement(1, now, NoAgreement, 3, 0, &[])),
                official: None,
            })
        );
    }
}

#[tokio::test]
async fn the_past_agreement_is_recomputed_with_the_related_members_before_the_change() {
    let f = Fixture::with_related(&[A]).await;
    f.propose(Vec::new()).await;
    f.agree(A).await;
    let t0 = f.version().await;
    let first = f.revise_material(f.material, "Second team dropped").await;
    // B becomes related after the change; the past agreement stays as it was.
    f.relate(B).await;
    let t1 = f.version().await;
    let first_row = f.impact(C).await.changes[0].clone();
    assert_eq!(
        first_row.decision,
        Some(undetermined(agreement(
            1,
            t0,
            TooFewRelatedMembers,
            1,
            1,
            &[]
        )))
    );
    // The affected people are the current related members.
    assert_eq!(first_row.people, related_people());
    f.agree(A).await;
    f.state(B, "Hold").await;
    let second = f.revise_material(f.material, "Third team joined").await;
    let t2 = f.version().await;
    for member in [A, B] {
        f.agree(member).await;
    }
    let third = f.revise_material(f.material, "Pilot extended").await;
    let t3 = f.version().await;
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        let versions: Vec<u64> = read
            .changes
            .iter()
            .map(|change| change.topic_version)
            .collect();
        assert_eq!(versions, [t3, t2, t0 + 1], "newest first");
        assert_eq!(
            read.changes
                .iter()
                .map(|change| change.decision.clone())
                .collect::<Vec<_>>(),
            [
                Some(undetermined(agreement(
                    1,
                    t2,
                    Agreement,
                    2,
                    2,
                    &["mina", "zara"]
                ))),
                Some(undetermined(agreement(1, t1, NoAgreement, 2, 1, &[]))),
                Some(undetermined(agreement(
                    1,
                    t0,
                    TooFewRelatedMembers,
                    1,
                    1,
                    &[]
                ))),
            ],
            "viewer {viewer}"
        );
        assert_eq!(
            read.changes
                .iter()
                .map(|change| change.recorded_at_micros)
                .collect::<Vec<_>>(),
            [
                f.recorded_at(third),
                f.recorded_at(second),
                f.recorded_at(first)
            ]
        );
        assert_eq!(
            read.changes
                .iter()
                .map(|change| change.causes.clone())
                .collect::<Vec<_>>(),
            [
                vec![revised(MATERIAL, 3)],
                vec![revised(MATERIAL, 2)],
                vec![revised(MATERIAL, 1)],
            ]
        );
        assert_eq!(
            read.current.unwrap().agreement,
            Some(agreement(1, t3, NoAgreement, 2, 0, &[]))
        );
    }
}

#[tokio::test]
async fn a_later_official_version_makes_the_row_s_official_version_past() {
    let f = Fixture::new().await;
    f.propose(Vec::new()).await;
    f.agree_and_officialize().await;
    let t0 = f.version().await;
    let first_execution = f.register(A, "zara", Reversibility::Reversible).await;
    f.revise_material(f.material, "Second team dropped").await;
    let t1 = f.version().await;
    f.revise_decision(Vec::new()).await;
    f.agree_and_officialize().await;
    let second_execution = f.register(B, "mina", Reversibility::Unclassified).await;
    f.revise_material(f.material, "Third team joined").await;
    let t2 = f.version().await;
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        let [newer, older] = read.changes.as_slice() else {
            panic!("two rows for viewer {viewer}");
        };
        assert_eq!(
            newer.official,
            Some(reconsidered(official(2, 2, t1, None, false), 2, true))
        );
        assert_eq!(
            newer.executions,
            f.execution_wires(&[second_execution]).await
        );
        assert_eq!(
            newer.people,
            [
                person("mina", false, true, &[second_execution]),
                person("owner", true, false, &[]),
                person("zara", false, true, &[]),
            ]
        );
        assert_eq!(
            newer.decision,
            Some(undetermined(agreement(
                2,
                t1,
                Agreement,
                2,
                2,
                &["mina", "zara"]
            )))
        );
        assert_eq!(
            older.official,
            Some(reconsidered(official(1, 1, t0, Some(2), false), 1, true))
        );
        // Officializing version 2 closed reconsideration 1; the next change
        // opened reconsideration 2 of version 2.
        assert_eq!(
            read.reconsiderations
                .iter()
                .map(|item| (
                    item.reconsideration,
                    item.official_version,
                    item.status,
                    item.reofficialized_as
                ))
                .collect::<Vec<_>>(),
            [
                (2, 2, ReconsiderationStatusWire::Open, None),
                (1, 1, ReconsiderationStatusWire::Reofficialized, Some(2)),
            ],
            "viewer {viewer}"
        );
        assert_eq!(
            older.executions,
            f.execution_wires(&[first_execution]).await
        );
        assert_eq!(
            older.people,
            [
                person("mina", false, true, &[]),
                person("owner", true, false, &[]),
                person("zara", false, true, &[first_execution]),
            ]
        );
        assert_eq!(
            read.current,
            Some(ImpactCurrentWire {
                agreement: Some(agreement(2, t2, NoAgreement, 2, 0, &[])),
                official: Some(ImpactOfficialRecordWire {
                    official_version: 2,
                    wording_version: 2,
                    topic_version: t1,
                }),
            })
        );
        if matches!(viewer, A | B) {
            assert_eq!(older.my_understanding, checked(t0, Some(t1)));
            assert_eq!(newer.my_understanding, checked(t1, None));
        }
    }
}

#[tokio::test]
async fn executions_carry_their_5_3_state_judgment_and_completion() {
    let f = Fixture::new().await;
    f.propose(Vec::new()).await;
    f.agree_and_officialize().await;
    let held = f.register(A, "zara", Reversibility::Unclassified).await;
    let pending = f.register(B, "mina", Reversibility::Irreversible).await;
    for judge in [OWNER, A, B] {
        f.judge(judge, held, Maintain).await;
    }
    f.complete(A, held).await;
    f.judge(OWNER, pending, Stop).await;
    f.revise_material(f.material, "Second team dropped").await;
    let executions = f.impact(C).await.changes[0].executions.clone();
    assert_eq!(executions, f.execution_wires(&[held, pending]).await);
    let [first, second] = executions.as_slice() else {
        panic!("two executions");
    };
    assert_eq!(first.state, ExecutionStateWire::Maintained);
    assert_eq!(first.held, Some(ExecutionJudgmentWire::Maintain));
    assert!(first.completed);
    assert_eq!(first.reversibility, ReversibilityWire::Unclassified);
    assert!(first.treated_as_irreversible);
    assert_eq!(
        first.judgment_request, None,
        "a complete execution is untouched"
    );
    // The opening closed the round holding the owner's Stop and halted the
    // incomplete irreversible execution.
    assert_eq!(second.state, ExecutionStateWire::Halted);
    assert_eq!(second.round_status, RoundStatusWire::NotStated);
    assert_eq!(second.held, None);
    assert!(!second.completed);
    assert_eq!(
        second
            .judgment_request
            .map(|request| (request.reconsideration, request.effect)),
        Some((1, JudgmentRequestEffectWire::Halted))
    );
    // Reading changes no execution.
    assert_eq!(f.execution_wires(&[held, pending]).await, executions);
    assert_eq!(
        f.impact(C).await.changes[0].people,
        [
            person("mina", false, true, &[pending]),
            person("owner", true, false, &[]),
            person("zara", false, true, &[held]),
        ]
    );
}

#[tokio::test]
async fn my_understanding_is_only_the_viewer_s_own_check() {
    let f = Fixture::new().await;
    f.align(OWNER).await;
    let owner_checked = f.version().await;
    f.revise_purpose().await;
    f.align(A).await;
    let b = f.version().await;
    let source = f.revise_material(f.material, "Second team dropped").await;
    let t = b + 1;
    assert_eq!(f.version().await, t);
    let mine = |read: &ImpactReviewWire| read.changes[0].my_understanding;
    // A checked just before the change; the owner's older check was not
    // invalidated by it; B and C never checked.
    assert_eq!(mine(&f.impact(A).await), checked(b, None));
    for viewer in [OWNER, B, C] {
        assert_eq!(mine(&f.impact(viewer).await), None, "viewer {viewer}");
    }
    // A check invalidated by this very source counts too.
    let alignment = f
        .store
        .events()
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::AlignmentRecorded(event) if event.member == id(OWNER) => {
                Some(event.alignment_id)
            }
            _ => None,
        })
        .expect("owner check");
    f.inject(vec![(
        alignment,
        f.ids_event(),
        DomainEvent::AlignmentInvalidated(AlignmentInvalidated {
            schema_version: 1,
            alignment_id: alignment,
            topic_id: f.topic,
            member: id(OWNER),
            topic_version: t,
            material_id: Some(f.material),
            material_version: Some(2),
            cause: Some(ChangeCause {
                kind: ChangeCauseKind::MaterialRevised,
                target: ChangeTarget::Material { id: f.material },
                event_id: source,
            }),
        }),
    )])
    .await;
    assert_eq!(mine(&f.impact(OWNER).await), checked(owner_checked, None));
    // The earliest check at or after the change is the check again.
    for viewer in [A, OWNER] {
        f.align(viewer).await;
    }
    f.revise_material(f.material, "Third team joined").await;
    for viewer in [A, OWNER] {
        f.align(viewer).await;
    }
    let t2 = f.version().await;
    let read = f.impact(A).await;
    assert_eq!(read.changes[1].my_understanding, checked(b, Some(t)));
    assert_eq!(read.changes[0].my_understanding, checked(t, Some(t2)));
    let read = f.impact(OWNER).await;
    assert_eq!(
        read.changes[1].my_understanding,
        checked(owner_checked, Some(t))
    );
    assert_eq!(read.changes[0].my_understanding, checked(t, Some(t2)));
    for viewer in [B, C] {
        let read = f.impact(viewer).await;
        assert!(read
            .changes
            .iter()
            .all(|change| change.my_understanding.is_none()));
    }
}

#[tokio::test]
async fn members_read_the_same_rows_without_private_records_or_identifiers() {
    let f = Fixture::new().await;
    let x = f.record_claim(X_TEXT, VERIFIED, None, &[f.material]).await;
    f.raise(C, x, OBJECTION).await;
    let private = f
        .register_material(B, SECRET_PRIVATE_TITLE, "Only me")
        .await;
    f.propose(Vec::new()).await;
    f.agree_and_officialize().await;
    f.align(C).await;
    f.register(A, "zara", Reversibility::Irreversible).await;
    f.revise_material(f.material, "Second team dropped").await;

    let mut normalized = Vec::new();
    for viewer in VIEWERS {
        let recorder = Recorder::new(&f);
        let (read, _) = recorder
            .service(&f)
            .read_reflected(id(viewer), f.topic)
            .await
            .expect("impact review");
        assert_eq!(recorder.reads(), (1, 1, 0), "viewer {viewer}");
        recorder.assert_access_follows_every_fetch();
        // Never another member's check, statement or relation reason, nor
        // an Only-me material: not even read from the content store.
        let read_refs: BTreeSet<Uuid> = recorder
            .gets()
            .iter()
            .map(|reference| reference.content_id)
            .collect();
        assert!(read_refs.is_disjoint(&f.private_refs()), "viewer {viewer}");
        let json = serde_json::to_string(&read).unwrap();
        assert!(!json.contains(&private.to_string()), "viewer {viewer}");
        for member in [OWNER, A, B, C, OUTSIDER] {
            assert!(!json.contains(&id(member).to_string()), "viewer {viewer}");
        }
        assert!(!json.contains(&f.topic.to_string()), "viewer {viewer}");
        assert_eq!(
            uuids(&json),
            BTreeSet::from([x, f.material]),
            "viewer {viewer}"
        );
        assert!(!json.contains("SECRET_"), "viewer {viewer}");
        assert!(!json.contains("outsider"), "viewer {viewer}");
        normalized.push(shared(f.impact(viewer).await));
    }
    // Related, unrelated and the owner read the same apart from their own checks.
    for (index, read) in normalized.iter().enumerate() {
        assert_eq!(read, &normalized[0], "viewer {}", VIEWERS[index]);
    }
    let reads = [f.impact(A).await, f.impact(C).await];
    assert_eq!(
        reads[0].changes[0].my_understanding,
        checked(reads[0].changes[0].topic_version - 1, None)
    );
    assert_eq!(
        reads[1].changes[0].my_understanding,
        checked(reads[1].changes[0].topic_version - 1, None)
    );
    assert_eq!(f.impact(OWNER).await.changes[0].my_understanding, None);
}

#[tokio::test]
async fn only_me_material_activity_and_other_topics_make_no_row() {
    let f = Fixture::new().await;
    let x = f.record_claim(X_TEXT, VERIFIED, None, &[f.material]).await;
    f.revise_material(f.material, "Second team dropped").await;
    let before: Vec<String> = {
        let mut reads = Vec::new();
        for viewer in VIEWERS {
            reads.push(shared(f.impact(viewer).await));
        }
        reads
    };
    let version = f.version().await;

    // B's Only-me material, shared with C, then revised by B.
    let private = f
        .register_material(B, SECRET_PRIVATE_TITLE, "Only me")
        .await;
    let items = vec![ShareSelectionWire::Material {
        material_id: private,
    }];
    let preview = SharingService::new(f.store.clone(), f.store.clone(), f.store.clone())
        .preview(
            id(B),
            SharingPreviewRequestWire {
                topic_id: f.topic,
                items: items.clone(),
                recipients: vec![id(C)],
            },
        )
        .await
        .expect("share preview");
    let shares = handle_share_items(
        ShareItemsPorts {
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
            recipients: vec![id(C)],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .expect("share");
    for (index, viewer) in VIEWERS.into_iter().enumerate() {
        assert_eq!(shared(f.impact(viewer).await), before[index]);
    }
    ideapot_application::handle_stop_sharing(
        ideapot_application::StopSharingPorts {
            commit: f.store.as_ref(),
            reads: f.store.clone(),
            ids: &f.ids,
            clock: f.clock.as_ref(),
        },
        &human(B),
        ideapot_wire::StopSharingWire {
            command_id: f.command(),
            topic_id: f.topic,
            share_id: shares[0],
        },
    )
    .await
    .expect("stop sharing before revision");
    let shared_at = f.version().await;
    f.revise_material_by(f.topic, B, private, "SECRET_PRIVATE_REASON")
        .await;
    assert_eq!(
        f.version().await,
        shared_at,
        "an Only-me revision is not a topic change"
    );

    // Another topic with the same members changes too.
    let other = f.open_topic("Other").await;
    for member in [A, C] {
        f.member_in(other, member, MembershipAction::Admit).await;
    }
    let foreign = f
        .register_material_in(other, OWNER, "Foreign log", "Topic members")
        .await;
    f.revise_material_in(other, foreign, "Foreign reason").await;

    for (index, viewer) in VIEWERS.into_iter().enumerate() {
        let mut read = f.impact(viewer).await;
        let json = serde_json::to_string(&read).unwrap();
        assert!(!json.contains("Foreign"), "viewer {viewer}");
        assert!(!json.contains(&foreign.to_string()), "viewer {viewer}");
        assert!(!json.contains(&private.to_string()), "viewer {viewer}");
        assert_eq!(read.changes.len(), 1, "viewer {viewer}");
        assert_eq!(read.changes[0].claims[0].claim_id, x);
        // Apart from the topic version the read is what it was.
        read.topic_version = version;
        assert_eq!(shared(read), before[index], "viewer {viewer}");
    }
}

#[tokio::test]
async fn forged_or_hidden_sources_are_unverified_rows_without_details() {
    let f = Fixture::new().await;
    let x = f.record_claim(X_TEXT, VERIFIED, None, &[f.material]).await;
    f.raise(C, x, OBJECTION).await;
    f.propose(Vec::new()).await;
    f.agree_and_officialize().await;
    let t0 = f.version().await;
    let private = f.register_material(B, "Private notes", "Only me").await;
    f.clock.set_time(NOW_MS + 10_000);
    let private_revision = f
        .revise_material_by(f.topic, B, private, "Rewrote my notes")
        .await;

    // A material cause whose source event does not exist.
    f.clock.set_time(NOW_MS + 20_000);
    let forged_material = f
        .inject_advance(
            Some(ChangeCause {
                kind: ChangeCauseKind::MaterialRevised,
                target: ChangeTarget::Material { id: f.material },
                event_id: id(0x5707_F0F0_0001),
            }),
            Some((f.material, 1)),
        )
        .await;
    // A correction cause naming a real claim but no correcting review.
    f.clock.set_time(NOW_MS + 30_000);
    let forged_correction = f
        .inject_advance(
            Some(ChangeCause {
                kind: ChangeCauseKind::ClaimCorrected,
                target: ChangeTarget::Claim { id: x },
                event_id: id(0x5707_F0F0_0002),
            }),
            None,
        )
        .await;
    // A real cause whose source only B may see.
    f.clock.set_time(NOW_MS + 40_000);
    let hidden = f
        .inject_advance(
            Some(ChangeCause {
                kind: ChangeCauseKind::MaterialRevised,
                target: ChangeTarget::Material { id: private },
                event_id: private_revision,
            }),
            Some((private, 2)),
        )
        .await;
    let (t1, t2, t3) = (t0 + 1, t0 + 2, t0 + 3);
    assert_eq!(f.version().await, t3);

    let official_v1 = Some(official(1, 1, t0, None, false));
    let unverified_row = |t: u64, carrier: Uuid, before: ImpactAgreementWire| ImpactChangeWire {
        kinds: vec![Unverified],
        causes: vec![unverified(t)],
        // The forged decision part stays undetermined; the facts before the
        // change come from the public topic carrier.
        decision: Some(undetermined(before)),
        official: official_v1,
        ..row(t, f.recorded_at(carrier))
    };
    let forged_rows = [
        unverified_row(
            t2,
            forged_correction,
            agreement(1, t1, NoAgreement, 2, 0, &[]),
        ),
        unverified_row(
            t1,
            forged_material,
            agreement(1, t0, Agreement, 2, 2, &["mina", "zara"]),
        ),
    ];
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        assert_eq!(read.changes.len(), 3, "the same rows for everyone");
        let mut rows: Vec<ImpactChangeWire> = read.changes.clone();
        for change in &mut rows {
            change.my_understanding = None;
        }
        assert_eq!(rows[1..], forged_rows, "viewer {viewer}");
        let mine = if matches!(viewer, A | B) {
            checked(t0, None)
        } else {
            None
        };
        assert_eq!(read.changes[2].my_understanding, mine, "viewer {viewer}");
        let json = serde_json::to_string(&read).unwrap();
        if viewer == B {
            assert_eq!(
                rows[0],
                ImpactChangeWire {
                    kinds: vec![MaterialRevised],
                    causes: vec![revised("Private notes", 1)],
                    reason: Some("Rewrote my notes".into()),
                    changed_by: Some("mina".into()),
                    material_id: Some(private),
                    decision: Some(undetermined(agreement(1, t2, NoAgreement, 2, 0, &[]))),
                    official: official_v1,
                    recorded_at_micros: rows[0].recorded_at_micros,
                    ..row(t3, 0)
                }
            );
        } else {
            assert_eq!(
                rows[0],
                unverified_row(t3, hidden, agreement(1, t2, NoAgreement, 2, 0, &[])),
                "viewer {viewer}"
            );
            // Not even when the hidden source happened.
            assert_ne!(rows[0].recorded_at_micros, f.recorded_at(private_revision));
            assert!(!json.contains("Private notes"), "viewer {viewer}");
            assert!(!json.contains("Rewrote my notes"), "viewer {viewer}");
            assert!(!json.contains(&private.to_string()), "viewer {viewer}");
        }
    }
}

#[tokio::test]
async fn former_members_are_named_generically_and_leave_the_people_list() {
    let f = Fixture::new().await;
    let x = f.record_claim(X_TEXT, VERIFIED, None, &[f.material]).await;
    f.raise(C, x, OBJECTION).await;
    f.propose(Vec::new()).await;
    f.agree_and_officialize().await;
    let t0 = f.version().await;
    let number = f.register(A, "mina", Reversibility::Irreversible).await;
    f.access_lost(C, f.material, "The share link expired").await;
    for member in [B, C] {
        f.member(member, MembershipAction::Remove).await;
    }
    for viewer in [OWNER, A] {
        let read = f.impact(viewer).await;
        let change = &read.changes[0];
        assert_eq!(change.changed_by.as_deref(), Some(FORMER));
        assert_eq!(change.objections[0].raised_by, FORMER);
        assert_eq!(change.executions[0].number, number);
        assert_eq!(change.executions[0].assignee, FORMER);
        assert_eq!(
            change.decision.as_ref().unwrap().before,
            agreement(1, t0, Agreement, 2, 2, &[FORMER, "zara"])
        );
        assert_eq!(
            change.people,
            [
                person("owner", true, false, &[]),
                person("zara", false, true, &[]),
            ]
        );
        let json = serde_json::to_string(&read).unwrap();
        for member in [B, C] {
            assert!(!json.contains(&id(member).to_string()));
        }
        assert!(!json.contains("mina") && !json.contains("yuna"));
    }
}

#[tokio::test]
async fn outsiders_and_missing_topics_look_alike_after_one_snapshot() {
    let f = Fixture::new().await;
    f.record_claim(X_TEXT, VERIFIED, None, &[f.material]).await;
    f.revise_material(f.material, "Second team dropped").await;
    f.member(C, MembershipAction::Remove).await;
    let before = f.store.event_count();
    for (viewer, topic) in [(OUTSIDER, f.topic), (C, f.topic), (A, id(0x5707_0404))] {
        for reflected in [false, true] {
            let recorder = Recorder::new(&f);
            let service = recorder.service(&f);
            let result = if reflected {
                service.read_reflected(id(viewer), topic).await.map(|_| ())
            } else {
                service.impact_review(id(viewer), topic).await.map(|_| ())
            };
            assert_eq!(result, Err(WorkbenchError::NotFound), "viewer {viewer}");
            assert_eq!(recorder.reads(), (1, 0, 0), "viewer {viewer}");
            assert!(recorder.gets().is_empty(), "viewer {viewer}");
        }
    }
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn a_membership_loss_or_topic_advance_while_late_bodies_load_returns_nothing() {
    for (viewer, expected) in [(C, WorkbenchError::NotFound), (A, WorkbenchError::Conflict)] {
        let f = Fixture::new().await;
        let x = f.record_claim(X_TEXT, VERIFIED, None, &[f.material]).await;
        f.raise(C, x, OBJECTION).await;
        f.propose(Vec::new()).await;
        f.agree_and_officialize().await;
        let number = f.register(A, "zara", Reversibility::Irreversible).await;
        f.revise_material(f.material, "Second team dropped").await;
        // Hold the last body the read hydrates: the execution's name.
        let name = f.execution_name(number);
        let (recorder, reached, release) = Recorder::gated(&f, name.clone());
        let service = recorder.service(&f);
        let interfere = async {
            tokio::time::timeout(Duration::from_secs(10), reached)
                .await
                .expect("the read reaches the execution name")
                .expect("reached signal");
            // Every other body is already fetched and nothing is re-checked yet.
            assert_eq!(recorder.reads(), (1, 0, 0), "viewer {viewer}");
            if viewer == C {
                f.member(C, MembershipAction::Remove).await;
            } else {
                f.revise_material(f.material, "Third team joined").await;
            }
            release.send(()).expect("release the held fetch");
        };
        let (result, ()) = tokio::join!(service.read_reflected(id(viewer), f.topic), interfere);
        assert_eq!(result.map(|_| ()), Err(expected), "viewer {viewer}");
        // One snapshot and one access re-check after every fetch; never a
        // second snapshot.
        assert_eq!(recorder.reads(), (1, 1, 0), "viewer {viewer}");
        assert_eq!(recorder.gets().last(), Some(&name), "viewer {viewer}");
        recorder.assert_access_follows_every_fetch();
    }
}

#[tokio::test]
async fn one_request_takes_one_snapshot_one_access_read_and_each_body_once() {
    let f = Fixture::new().await;
    let x = f.record_claim(X_TEXT, VERIFIED, None, &[f.material]).await;
    f.raise(C, x, OBJECTION).await;
    f.propose(Vec::new()).await;
    f.agree_and_officialize().await;
    f.register(A, "zara", Reversibility::Irreversible).await;
    // Two rows that both reach X, its objection and the same material title.
    f.revise_material(f.material, "Second team dropped").await;
    f.revise_material(f.material, "Third team joined").await;
    let position = f.snapshot().await.access.authorization_position;
    let recorder = Recorder::new(&f);
    let (review, read_position) = recorder
        .service(&f)
        .impact_review(id(A), f.topic)
        .await
        .expect("impact model");
    assert_eq!(read_position, position);
    assert_eq!(review.changes.len(), 2);
    assert_eq!(recorder.reads(), (1, 1, 0));
    recorder.assert_access_follows_every_fetch();
    let gets = recorder.gets();
    for (index, reference) in gets.iter().enumerate() {
        assert!(
            !gets[..index].contains(reference),
            "{reference:?} was read twice"
        );
    }
    let events = f.store.events();
    let claim_body = events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::ClaimRecorded(event) if event.claim_id == x => Some(event.body.clone()),
            _ => None,
        })
        .unwrap();
    let title = events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::MaterialRegistered(event) if event.material_id == f.material => {
                Some(event.title.clone())
            }
            _ => None,
        })
        .unwrap();
    let objection_reason = events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::ObjectionRaised(event) if event.claim_id == x => {
                Some(event.reason.clone())
            }
            _ => None,
        })
        .unwrap();
    for reference in [claim_body, title, objection_reason] {
        assert_eq!(
            gets.iter().filter(|read| **read == reference).count(),
            1,
            "{reference:?}"
        );
    }
    // The wire read takes the same reads.
    let recorder = Recorder::new(&f);
    let (wire, read_position) = recorder
        .service(&f)
        .read_reflected(id(C), f.topic)
        .await
        .expect("impact read");
    assert_eq!(read_position, position);
    assert_eq!(wire.changes.len(), 2);
    assert_eq!(recorder.reads(), (1, 1, 0));
    recorder.assert_access_follows_every_fetch();
}

#[tokio::test]
async fn objections_follow_the_order_they_were_raised_not_their_ids() {
    let f = Fixture::new().await;
    let x = f.record_claim(X_TEXT, VERIFIED, None, &[f.material]).await;
    // Raised first with an id sorting after every generated one, then with a
    // generated id, then with an id sorting before it.
    let first = id(0x5707_FFFF_0000_0001);
    f.raise_with_id(first, C, x, "Raised first").await;
    let second = f.raise(A, x, "Raised second").await;
    let third = id(0x10);
    f.raise_with_id(third, B, x, "Raised third").await;
    assert!(
        third < second && second < first,
        "the id order is the reverse of the ledger order"
    );
    f.revise_material(f.material, "Second team dropped").await;
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        let objections: Vec<(&str, &str)> = read.changes[0]
            .objections
            .iter()
            .map(|objection| (objection.raised_by.as_str(), objection.reason.as_str()))
            .collect();
        assert_eq!(
            objections,
            [
                ("yuna", "Raised first"),
                ("zara", "Raised second"),
                ("mina", "Raised third"),
            ],
            "viewer {viewer}"
        );
        assert!(read.changes[0]
            .objections
            .iter()
            .all(|objection| objection.claim_id == x
                && objection.status == ImpactObjectionStatusWire::Reviewing));
    }
}

// ── Participation scope (S-09 `#impact-scope`) ──────────────────────────────

const SCOPE_IMPACT: &str = "My team runs the pilot rollout";
const SCOPE_REASON: &str = "I operate the rollout scripts";

impl Fixture {
    fn scope_ports(&self) -> ideapot_application::TopicCommandPorts<'_> {
        ideapot_application::TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    /// `who` objects to being left out; the receipt's (number, version).
    async fn object(&self, who: u128) -> (u64, u64) {
        let receipt = ideapot_application::raise_scope_objection(
            &self.scope_ports(),
            &human(who),
            ideapot_application::RaiseScopeObjectionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                impact: SCOPE_IMPACT.into(),
                reason: SCOPE_REASON.into(),
            },
        )
        .await
        .expect("participation objection");
        (receipt.objection, receipt.version)
    }

    /// `who` judges objection 1 at `version` with `reason`; the objection's
    /// version after the commit.
    async fn judge_scope(
        &self,
        who: u128,
        version: u64,
        judgment: ideapot_application::ScopeJudgment,
        reason: &str,
    ) -> Result<u64, WorkbenchError> {
        ideapot_application::judge_scope_objection(
            &self.scope_ports(),
            &human(who),
            ideapot_application::JudgeScopeObjectionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                objection: 1,
                version,
                judgment,
                reason: reason.into(),
            },
        )
        .await
        .map(|receipt| receipt.version)
    }
}

fn related_member(handle: &str, reason: &str) -> ideapot_wire::RelatedMemberWire {
    ideapot_wire::RelatedMemberWire {
        handle: handle.into(),
        reason: reason.into(),
    }
}

/// Each required party as (handle, owner, objector, related, latest judgment
/// with its reason and topic version).
type Party = (
    String,
    bool,
    bool,
    bool,
    Option<(ideapot_wire::ScopeJudgmentWire, String, u64)>,
);

fn parties(objection: &ideapot_wire::ScopeObjectionWire) -> Vec<Party> {
    objection
        .parties
        .iter()
        .map(|party| {
            (
                party.handle.clone(),
                party.owner,
                party.objector,
                party.related,
                party.judgment.as_ref().map(|statement| {
                    assert_eq!(statement.party, party.handle);
                    (
                        statement.judgment,
                        statement.reason.clone(),
                        statement.topic_version,
                    )
                }),
            )
        })
        .collect()
}

#[tokio::test]
async fn the_participation_scope_lists_related_reasons_for_every_member_alike() {
    let f = Fixture::new().await;
    let mut shared_reads = BTreeSet::new();
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        assert_eq!(
            read.scope.related,
            [
                related_member("mina", RELATION),
                related_member("zara", RELATION)
            ],
            "viewer {viewer}"
        );
        // Only a current member who is not related may object; the owner is
        // not related here.
        assert_eq!(
            read.scope.viewer_may_raise,
            matches!(viewer, OWNER | C),
            "viewer {viewer}"
        );
        assert_eq!(read.scope.viewer_open_objection, None);
        assert!(read.scope.objections.is_empty());
        assert!(read.changes.is_empty());
        shared_reads.insert(shared(read));
    }
    assert_eq!(shared_reads.len(), 1);
    assert!(matches!(
        f.service().read_reflected(id(OUTSIDER), f.topic).await,
        Err(WorkbenchError::NotFound)
    ));
}

#[tokio::test]
async fn an_objection_reads_its_parties_and_status_until_every_party_accepts() {
    use ideapot_application::ScopeJudgment::{Accept, Reject};
    use ideapot_wire::{
        ScopeJudgmentWire as J, ScopeObjectionStatusWire as Status, ScopeOutcomeWire,
        ScopePendingWire as Pending,
    };
    let f = Fixture::new().await;
    f.propose(Vec::new()).await;
    f.agree_and_officialize().await;
    let t = f.version().await;
    let party = |handle: &str, roles: (bool, bool, bool), judgment: Option<(J, &str)>| -> Party {
        (
            handle.into(),
            roles.0,
            roles.1,
            roles.2,
            judgment.map(|(judgment, reason)| (judgment, reason.to_owned(), t)),
        )
    };
    const OWNER_ROLE: (bool, bool, bool) = (true, false, false);
    const OBJECTOR_ROLE: (bool, bool, bool) = (false, true, false);
    const RELATED_ROLE: (bool, bool, bool) = (false, false, true);

    // The unrelated member objects: under review, the objection's own Accept
    // counted; the owner first, then the objector, then related by handle.
    assert_eq!(f.object(C).await, (1, 2));
    assert_eq!(f.version().await, t, "raising never advances the topic");
    let mut shared_reads = BTreeSet::new();
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        assert_eq!(
            read.scope.viewer_may_raise,
            viewer == OWNER,
            "viewer {viewer}"
        );
        assert_eq!(
            read.scope.viewer_open_objection,
            (viewer == C).then_some(1),
            "viewer {viewer}"
        );
        let [objection] = read.scope.objections.as_slice() else {
            panic!("one objection: {:?}", read.scope.objections);
        };
        assert_eq!(
            (
                objection.objection,
                objection.version,
                objection.objector.as_str(),
                objection.raised_topic_version,
                objection.raised_at_micros,
                objection.impact.as_str(),
                objection.reason.as_str(),
                objection.status,
                objection.pending,
                objection.stated,
                objection.required,
                objection.resolution.is_none(),
            ),
            (
                1,
                2,
                "yuna",
                t,
                f.clock.now_micros(),
                SCOPE_IMPACT,
                SCOPE_REASON,
                Status::Reviewing,
                None,
                1,
                4,
                true,
            ),
            "viewer {viewer}"
        );
        assert!(objection.viewer_may_judge, "viewer {viewer}");
        assert_eq!(
            parties(objection),
            [
                party("owner", OWNER_ROLE, None),
                party("yuna", OBJECTOR_ROLE, Some((J::Accept, SCOPE_REASON))),
                party("mina", RELATED_ROLE, None),
                party("zara", RELATED_ROLE, None),
            ],
            "viewer {viewer}"
        );
        assert!(read.changes.is_empty(), "no row before an acceptance");
        shared_reads.insert(shared(read));
    }
    assert_eq!(shared_reads.len(), 1, "every member reads the same record");

    // Zara accepts: still missing judgments.
    let version = f
        .judge_scope(A, 2, Accept, "Yuna runs the scripts")
        .await
        .unwrap();
    let read = f.impact(OWNER).await;
    let objection = &read.scope.objections[0];
    assert_eq!(
        (
            objection.version,
            objection.status,
            objection.pending,
            objection.stated,
            objection.required
        ),
        (3, Status::Unresolved, Some(Pending::Missing), 2, 4)
    );

    // Mina rejects: the judgments differ; the scope stays unchanged.
    let version = f
        .judge_scope(B, version, Reject, "The rollout is ours")
        .await
        .unwrap();
    let read = f.impact(C).await;
    let objection = &read.scope.objections[0];
    assert_eq!(
        (objection.status, objection.pending, objection.stated),
        (Status::Unresolved, Some(Pending::Differ), 3)
    );
    assert_eq!(
        parties(objection)[2],
        party(
            "mina",
            RELATED_ROLE,
            Some((J::Reject, "The rollout is ours"))
        )
    );
    assert_eq!(f.version().await, t);
    assert_eq!(read.scope.related.len(), 2);

    // The owner accepts, then mina changes to Accept: the last judgment
    // accepts it, relates yuna and advances the topic by two.
    let version = f
        .judge_scope(OWNER, version, Accept, "Owner agrees")
        .await
        .unwrap();
    assert_eq!(
        f.judge_scope(B, version, Accept, "Yuna should join").await,
        Ok(version + 2)
    );
    assert_eq!(f.version().await, t + 2);
    let accepted_by = [
        ("owner", "Owner agrees"),
        ("zara", "Yuna runs the scripts"),
        ("mina", "Yuna should join"),
        ("yuna", SCOPE_REASON),
    ];
    let sentence = format!(
        "Participation scope changed: yuna became a related member at Topic v{} after participation objection 1 was accepted.",
        t + 2
    );
    let agreement = ideapot_application::TopicAgreementService::new(
        f.store.clone(),
        f.store.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        assert_eq!(
            read.scope.related,
            [
                related_member("mina", RELATION),
                related_member("yuna", SCOPE_REASON),
                related_member("zara", RELATION),
            ],
            "viewer {viewer}"
        );
        assert_eq!(
            read.scope.viewer_may_raise,
            viewer == OWNER,
            "viewer {viewer}"
        );
        assert_eq!(read.scope.viewer_open_objection, None);
        let objection = &read.scope.objections[0];
        assert_eq!(
            (
                objection.status,
                objection.pending,
                objection.viewer_may_judge
            ),
            (Status::Accepted, None, false),
            "viewer {viewer}"
        );
        let resolution = objection.resolution.as_ref().expect("accepted");
        assert_eq!(
            (
                resolution.outcome,
                resolution.topic_version,
                resolution.related_from_topic_version
            ),
            (ScopeOutcomeWire::Accepted, t, Some(t + 2))
        );
        // In party order of the recorded resolution: owner, zara, mina, yuna.
        assert_eq!(
            resolution
                .judgments
                .iter()
                .map(|statement| (
                    statement.party.as_str(),
                    statement.judgment,
                    statement.reason.as_str(),
                    statement.topic_version
                ))
                .collect::<Vec<_>>(),
            accepted_by
                .iter()
                .map(|(party, reason)| (*party, J::Accept, *reason, t))
                .collect::<Vec<_>>()
        );

        // The acceptance is its own S-09 row: the participation cause, the
        // objection's reason, no changer, joined to reconsideration 1.
        let row = read
            .changes
            .iter()
            .find(|change| change.scope_objection == Some(1))
            .expect("acceptance row");
        assert_eq!(
            (
                row.kinds.as_slice(),
                row.causes.as_slice(),
                row.reason.as_deref(),
                row.changed_by.as_deref(),
                row.material_id,
                row.claims.is_empty() && row.objections.is_empty(),
                row.official.and_then(|official| official.reconsideration),
            ),
            (
                &[ImpactCauseKindWire::ParticipationScopeAccepted][..],
                &["yuna became a related member after participation objection 1 was accepted by every required party.".to_owned()][..],
                Some(SCOPE_REASON),
                None,
                None,
                true,
                Some(ImpactReconsiderationWire {
                    reconsideration: 1,
                    opened_by_this_change: true,
                }),
            ),
            "viewer {viewer}"
        );
        assert!(read.reconsiderations[0]
            .causes
            .iter()
            .any(|cause| cause.text == sentence && cause.opened));

        // S-08 explains why earlier statements are no longer current with the
        // same sentence, and no material change carries this cause.
        let s08 = agreement.read(id(viewer), f.topic).await.unwrap();
        let change = s08.context_change.expect("statements are not current");
        assert_eq!(change.since_topic_version, t);
        assert!(change.reasons.contains(&sentence), "{:?}", change.reasons);
        assert!(change.changes.is_empty());
    }

    // A decided objection takes no judgment.
    assert_eq!(
        f.judge_scope(A, version + 2, Reject, "Too late").await,
        Err(WorkbenchError::Invalid(
            ideapot_application::ScopeObjectionError::Resolved.to_string()
        ))
    );
}

#[tokio::test]
async fn a_relation_through_another_path_supersedes_and_a_removed_objector_is_a_former_member() {
    use ideapot_application::ScopeJudgment::Accept;
    use ideapot_wire::{ScopeObjectionStatusWire as Status, ScopePendingWire as Pending};

    // Related through the CLI while open: superseded, nobody judges it.
    let f = Fixture::new().await;
    f.object(C).await;
    f.relate(C).await;
    for viewer in VIEWERS {
        let read = f.impact(viewer).await;
        let objection = &read.scope.objections[0];
        assert_eq!(
            (
                objection.status,
                objection.pending,
                objection.resolution.is_none(),
                objection.viewer_may_judge
            ),
            (Status::Superseded, None, true, false),
            "viewer {viewer}"
        );
        assert_eq!(read.scope.viewer_open_objection, None);
        assert_eq!(
            read.scope.viewer_may_raise,
            viewer == OWNER,
            "viewer {viewer}"
        );
        assert!(read.changes.is_empty());
    }
    assert_eq!(
        f.judge_scope(A, 2, Accept, "Agreed").await,
        Err(WorkbenchError::Invalid(
            ideapot_application::ScopeObjectionError::Superseded.to_string()
        ))
    );

    // The objector removed: named generically, undecidable, never decided.
    let f = Fixture::new().await;
    f.object(C).await;
    f.member(C, MembershipAction::Remove).await;
    for viewer in [OWNER, A, B] {
        let read = f.impact(viewer).await;
        let objection = &read.scope.objections[0];
        assert_eq!(
            (
                objection.objector.as_str(),
                objection.status,
                objection.pending,
                objection.viewer_may_judge
            ),
            (
                FORMER,
                Status::Unresolved,
                Some(Pending::ObjectorNotMember),
                true
            ),
            "viewer {viewer}"
        );
        let json = serde_json::to_string(&read).unwrap();
        assert!(!json.contains("yuna"), "viewer {viewer}: {json}");
    }
    for judge in [OWNER, A, B] {
        let version = f.impact(OWNER).await.scope.objections[0].version;
        f.judge_scope(judge, version, Accept, "Agreed")
            .await
            .unwrap();
    }
    let read = f.impact(OWNER).await;
    assert_eq!(
        (
            read.scope.objections[0].status,
            read.scope.objections[0].pending
        ),
        (Status::Unresolved, Some(Pending::ObjectorNotMember))
    );
    assert!(read.changes.is_empty());
    assert_eq!(read.scope.related.len(), 2);
}
