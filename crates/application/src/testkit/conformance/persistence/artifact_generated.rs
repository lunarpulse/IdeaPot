// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 7 entry 1: generated PRD drafts. The draft body is a content
//! reference written by the same batch as the one `DraftGenerated` event on
//! the topic's generated stream (attributed to the topic workbench) and the
//! receipt; the batch declares the topic, official, generated and every used
//! source stream and the topic-wide guard. Both members read the same S-10;
//! replays, a different digest, stale versions and anything committed after
//! the judged snapshot, every commit fault and a withdrawn input behave the
//! same on every backend.
use super::client_relay_support::lp;
use super::officialization::officialization_events;
use super::*;
use crate::agreement::{decision_stream_id, official_stream_id};
use crate::services::workbench::WorkbenchError;
use crate::testkit::{
    determinism_fakes::FakeClock, determinism_fakes::FakeId, inspection::contains_uuid,
};
use crate::{
    generate_artifact, generated_artifact_stream_id, mark_artifact_official, update_artifact,
    ArtifactPorts, ArtifactService, GenerateArtifactReceipt, GenerateArtifactRequest,
    GeneratedArtifactEvent, MarkArtifactReceipt, MarkArtifactRequest, TopicSnapshotGuard,
    UpdateArtifactReceipt, UpdateArtifactRequest,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::artifact::{ArtifactStatusWire, ArtifactsWire, DraftStandingWire};
use ideapot_wire::MessageCodeWire;

pub(super) const TOPIC: Uuid = Uuid::from_u128(0x7A000);
const OTHER_TOPIC: Uuid = Uuid::from_u128(0x7A001);
const OWNER_AGREE: Uuid = Uuid::from_u128(0x7A010);
const MEMBER_AGREE: Uuid = Uuid::from_u128(0x7A011);
pub(super) const MATERIAL: Uuid = Uuid::from_u128(0x7A012);
const PREMISE_P: Uuid = Uuid::from_u128(0x7A013);
const PREMISE_Q: Uuid = Uuid::from_u128(0x7A014);
const OBJECTION: Uuid = Uuid::from_u128(0x7A015);
const OWNER_HANDLE: &str = "artifact_owner";
const MEMBER_HANDLE: &str = "artifact_member";
const WORDING: &str = "Adopt the written-decision pilot";
const CONDITIONS: &str = "Only reversible steps";
const UNCERTAINTY: &str = "Demand is unknown";
pub(super) const MATERIAL_TITLE: &str = "Pilot log";
const P_TEXT: &str = "Most decisions are written down";
const P_CONDITION: &str = "Confirm with the decision log audit";
const Q_TEXT: &str = "Teams keep meeting notes";
pub(super) const NOW_MILLIS: i64 = 1_762_300_000_000;
pub(super) const NOW_MICROS: i64 = NOW_MILLIS * 1_000;
const COMMAND: u128 = 0x7A731;
const LABEL: &str = "artifact_generated";

pub(super) fn human(id: Uuid) -> crate::Principal {
    crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

pub(super) fn reference(counter: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(0x7A020 + counter),
        version: 1,
    }
}

pub(super) fn write(counter: u128, body: &str) -> ContentWrite {
    ContentWrite {
        reference: reference(counter),
        body: body.into(),
    }
}

/// Synthetic handles keep names independent of the backend's account rows;
/// `pinned` hands a command the snapshot taken before a competing commit.
struct NamedWorkbench {
    inner: Arc<dyn WorkbenchReadPort>,
    pinned: Option<WorkbenchSnapshot>,
    owner: Uuid,
    member: Uuid,
}

#[async_trait]
impl WorkbenchReadPort for NamedWorkbench {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let snapshot = match &self.pinned {
            Some(snapshot) => {
                (snapshot.access.facts.topic_id == topic_id).then(|| snapshot.clone())
            }
            None => self.inner.workbench_snapshot(topic_id).await?,
        };
        Ok(snapshot.map(|mut snapshot| {
            snapshot.handles.insert(self.owner, OWNER_HANDLE.into());
            snapshot.handles.insert(self.member, MEMBER_HANDLE.into());
            snapshot
        }))
    }
}

/// Records every candidate batch; with `capture` it commits nothing and
/// reports the backend unavailable so a fault can be injected on exactly the
/// batch the real command assembled.
struct ObservedCommit {
    inner: Arc<dyn CommitPort>,
    capture: bool,
    batches: std::sync::Mutex<Vec<CommitBatch>>,
}

#[async_trait]
impl CommitPort for ObservedCommit {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.inner.acquire_command_guard(key).await
    }
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&crate::TopicSnapshotGuard>,
        expected_versions: &[crate::ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, crate::ports::PortError> {
        self.inner
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.inner.lookup_idempotent(key, digest).await
    }
    async fn commit(&self, candidate: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.batches.lock().unwrap().push(candidate.clone());
        if self.capture {
            return Err(PortError::Unavailable("captured".into()));
        }
        self.inner.commit(candidate).await
    }
}

impl ObservedCommit {
    fn new(inner: Arc<dyn CommitPort>, capture: bool) -> Self {
        Self {
            inner,
            capture,
            batches: std::sync::Mutex::new(Vec::new()),
        }
    }
    fn last(&self) -> CommitBatch {
        self.batches.lock().unwrap().last().unwrap().clone()
    }
    fn count(&self) -> usize {
        self.batches.lock().unwrap().len()
    }
}

/// The real generation command and the S-10 read over the named workbench.
struct Commands<'a> {
    p: &'a PersistencePorts,
    commit: &'a ObservedCommit,
    ids: &'a FakeId,
    clock: &'a Arc<FakeClock>,
    owner: Uuid,
    member: Uuid,
}

impl Commands<'_> {
    fn named(&self, pinned: Option<WorkbenchSnapshot>) -> NamedWorkbench {
        NamedWorkbench {
            inner: self.p.workbench.clone(),
            pinned,
            owner: self.owner,
            member: self.member,
        }
    }

    async fn generate(
        &self,
        pinned: Option<WorkbenchSnapshot>,
        who: Uuid,
        request: GenerateArtifactRequest,
    ) -> Result<GenerateArtifactReceipt, WorkbenchError> {
        let reads = self.named(pinned);
        generate_artifact(
            &ArtifactPorts {
                commit: self.commit,
                reads: &reads,
                content: self.p.content.as_ref(),
                ids: self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            request,
        )
        .await
    }

    async fn read(&self, viewer: Uuid, topic: Uuid) -> Result<ArtifactsWire, WorkbenchError> {
        ArtifactService::new(
            Arc::new(self.named(None)),
            self.p.access.clone(),
            self.p.content.clone(),
            self.clock.clone(),
        )
        .read_reflected(viewer, topic)
        .await
        .map(|(mut read, _)| {
            read.read_at_micros = 0;
            read
        })
    }

    /// The request of a member who just read the S-10 view.
    async fn request(&self, command: u128, read: &ArtifactsWire) -> GenerateArtifactRequest {
        GenerateArtifactRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(command),
            kind: "prd".into(),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        }
    }

    /// The S-09 read of `viewer` over the named workbench.
    async fn review(&self, viewer: Uuid) -> Result<ideapot_wire::ImpactReviewWire, WorkbenchError> {
        crate::ImpactReviewService::new(
            Arc::new(self.named(None)),
            self.p.access.clone(),
            self.p.content.clone(),
            self.clock.clone(),
        )
        .read_reflected(viewer, TOPIC)
        .await
        .map(|(mut read, _)| {
            read.read_at_micros = 0;
            read
        })
    }

    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.p
            .workbench
            .workbench_snapshot(TOPIC)
            .await
            .unwrap()
            .unwrap()
    }
}

/// Independent oracle of the request digest bytes.
fn digest(topic_version: u64, official_version: u64, generated_version: u64) -> [u8; 32] {
    let mut hasher = Sha256::new();
    lp(&mut hasher, "artifact-generate-v1");
    hasher.update(TOPIC.as_bytes());
    lp(&mut hasher, "prd");
    hasher.update(topic_version.to_be_bytes());
    hasher.update(official_version.to_be_bytes());
    hasher.update(generated_version.to_be_bytes());
    hasher.finalize().into()
}

/// Raw fixture at topic version 4: the owner opens the topic, admits the
/// member and relates both; a topic-members material "Pilot log"; claim P (a
/// conditional assumption with a condition citing the material at v1) and
/// claim Q (an if premise) with `P DependsOn Q`; the owner proposes wording
/// v1 with conditions, uncertainty and the premise P; both agree; the member
/// officializes.
async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let mut seed = batch(
        owner,
        0x7A050,
        &[
            (TOPIC, 0, 4),
            (MATERIAL, 0, 1),
            (PREMISE_Q, 0, 1),
            (PREMISE_P, 0, 2),
            (decision, 0, 1),
            (OWNER_AGREE, 0, 1),
            (MEMBER_AGREE, 0, 1),
            (official, 0, 1),
        ],
    );
    seed.content_writes = vec![
        write(0, "Generated artifact pilot"),
        write(1, "Decide the pilot"),
        write(2, "Takes part in the pilot"),
        write(3, WORDING),
        write(4, CONDITIONS),
        write(5, "Agreed on the pilot"),
        write(6, UNCERTAINTY),
        write(7, MATERIAL_TITLE),
        write(8, "Day one notes"),
        write(9, P_TEXT),
        write(10, P_CONDITION),
        write(11, Q_TEXT),
    ];
    let statement = |statement_id: Uuid, who: Uuid| {
        DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
            schema_version: 1,
            statement_id,
            decision_id: decision,
            topic_id: TOPIC,
            member: who,
            wording_version: 1,
            topic_version: 4,
            position: crate::DecisionPosition::Agree,
            reason: reference(5),
            audience: crate::StatementAudience::Holder,
        })
    };
    let claim = |claim_id: Uuid,
                 body: u128,
                 state: crate::EpistemicState,
                 condition: Option<ContentRef>,
                 evidence: Vec<crate::MaterialCitation>| {
        DomainEvent::ClaimRecorded(crate::ClaimRecorded {
            proposal_origin: None,
            schema_version: 1,
            claim_id,
            topic_id: TOPIC,
            body: reference(body),
            form: crate::ContributionForm::Claim,
            state,
            evidence,
            condition,
            scope: None,
            review_result: None,
            contributor: owner,
            interprets: None,
        })
    };
    officialization_events(
        &mut seed,
        vec![
            DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: TOPIC,
                owner_id: owner,
                title: reference(0),
                purpose: reference(1),
            })),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: member,
            }),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: owner,
                reason: reference(2),
            }),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: member,
                reason: reference(2),
            }),
            DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                schema_version: 1,
                material_id: MATERIAL,
                topic_id: TOPIC,
                title: reference(7),
                body: reference(8),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: crate::MaterialAudience::TopicMembers,
                registered_by: owner,
                attachment: None,
                offline: None,
                connector: None,
            }),
            claim(
                PREMISE_Q,
                11,
                crate::EpistemicState::IfPremise,
                None,
                Vec::new(),
            ),
            claim(
                PREMISE_P,
                9,
                crate::EpistemicState::ConditionalAssumption,
                Some(reference(10)),
                vec![crate::MaterialCitation {
                    material_id: MATERIAL,
                    version: 1,
                }],
            ),
            DomainEvent::ClaimRelated(crate::ClaimRelated {
                schema_version: 1,
                claim_id: PREMISE_P,
                topic_id: TOPIC,
                related_claim_id: PREMISE_Q,
                kind: crate::RelationKind::DependsOn,
                recorded_by: owner,
            }),
            DomainEvent::DecisionProposed(crate::DecisionProposed {
                schema_version: 1,
                decision_id: decision,
                topic_id: TOPIC,
                topic_version: 4,
                wording: reference(3),
                conditions: Some(reference(4)),
                uncertainty: Some(reference(6)),
                proposed_by: owner,
                premises: Some(vec![PREMISE_P]),
            }),
            statement(OWNER_AGREE, owner),
            statement(MEMBER_AGREE, member),
            DomainEvent::DecisionOfficialized(crate::DecisionOfficialized {
                schema_version: 1,
                official_version: 1,
                decision_id: decision,
                topic_id: TOPIC,
                wording_version: 1,
                topic_version: 4,
                wording: reference(3),
                conditions: Some(reference(4)),
                uncertainty: Some(reference(6)),
                agreements: vec![
                    crate::OfficialAgreement {
                        member: owner,
                        statement_id: OWNER_AGREE,
                    },
                    crate::OfficialAgreement {
                        member,
                        statement_id: MEMBER_AGREE,
                    },
                ],
                officialized_by: member,
            }),
        ],
    );
    for recorded in &mut seed.events {
        recorded.header.recorded_at = NOW_MICROS - 1_000_000;
    }
    p.commit
        .commit(seed)
        .await
        .expect("artifact_generated: seed");
}

/// A competing commit after the judged snapshot.
#[derive(Debug, Clone, Copy)]
pub(super) enum Competing {
    NewObjection,
    Reofficialization,
    MemberRemoval,
    MaterialWithdrawal,
}

pub(super) async fn compete(p: &PersistencePorts, owner: Uuid, member: Uuid, competing: Competing) {
    let official = official_stream_id(TOPIC);
    let (mut candidate, event, write_reason) = match competing {
        Competing::NewObjection => (
            batch(member, 0x7A060, &[(OBJECTION, 0, 1)]),
            DomainEvent::ObjectionRaised(crate::ObjectionRaised {
                schema_version: 1,
                objection_id: OBJECTION,
                topic_id: TOPIC,
                claim_id: PREMISE_Q,
                claim_version: 1,
                cited_evidence: None,
                reason: reference(20),
                raised_by: member,
            }),
            Some("Late objection reason"),
        ),
        Competing::Reofficialization => (
            batch(member, 0x7A061, &[(official, 1, 1)]),
            DomainEvent::DecisionOfficialized(crate::DecisionOfficialized {
                schema_version: 1,
                official_version: 2,
                decision_id: decision_stream_id(TOPIC),
                topic_id: TOPIC,
                wording_version: 1,
                topic_version: 4,
                wording: reference(3),
                conditions: Some(reference(4)),
                uncertainty: Some(reference(6)),
                agreements: vec![
                    crate::OfficialAgreement {
                        member: owner,
                        statement_id: OWNER_AGREE,
                    },
                    crate::OfficialAgreement {
                        member,
                        statement_id: MEMBER_AGREE,
                    },
                ],
                officialized_by: member,
            }),
            None,
        ),
        Competing::MemberRemoval => (
            batch(owner, 0x7A062, &[(TOPIC, 4, 1)]),
            DomainEvent::TopicMemberRemoved(crate::TopicMemberRemoved {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: member,
            }),
            None,
        ),
        Competing::MaterialWithdrawal => (
            batch(owner, 0x7A063, &[(MATERIAL, 1, 1)]),
            DomainEvent::MaterialWithdrawn(crate::MaterialWithdrawn {
                schema_version: 1,
                material_id: MATERIAL,
                topic_id: TOPIC,
                withdrawn_by: owner,
                reason: reference(25),
            }),
            Some("Wrong file"),
        ),
    };
    // Each competing commit has its own content slot, so two of them can
    // land in one store.
    let slot = if matches!(competing, Competing::MaterialWithdrawal) {
        25
    } else {
        20
    };
    candidate.content_writes = write_reason
        .map(|reason| vec![write(slot, reason)])
        .unwrap_or_default();
    officialization_events(&mut candidate, vec![event]);
    candidate.events[0].header.recorded_at = NOW_MICROS - 500_000;
    p.commit
        .commit(candidate)
        .await
        .unwrap_or_else(|error| panic!("{LABEL}: competing {competing:?}: {error:?}"));
}

fn draft_of(recorded: &RecordedDomainEvent) -> &crate::DraftGenerated {
    match &recorded.event {
        DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft)) => draft,
        other => panic!("{LABEL}: not a generated draft: {other:?}"),
    }
}

/// One fresh store with the seed and the commands over it.
pub(super) async fn fixture(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
) -> PersistencePorts {
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    p
}

pub(super) async fn artifact_generated(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let official = official_stream_id(TOPIC);
    let decision = decision_stream_id(TOPIC);
    let generated = generated_artifact_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let ids = FakeId::new(0x7A800, 0x7A800);

    let p = fixture(h, owner, member).await;
    // Another topic that must stay untouched.
    let mut other = batch(owner, 0x7A051, &[(OTHER_TOPIC, 0, 1)]);
    other.content_writes = vec![write(30, "Other topic"), write(31, "Other purpose")];
    officialization_events(
        &mut other,
        vec![DomainEvent::TopicOpened(crate::decide_open_topic(
            crate::OpenTopic {
                topic_id: OTHER_TOPIC,
                owner_id: owner,
                title: reference(30),
                purpose: reference(31),
            },
        ))],
    );
    p.commit
        .commit(other)
        .await
        .expect("artifact_generated: other topic");
    let other_events = p.reader.load_events(OTHER_TOPIC).await.unwrap();

    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };

    // Before any draft both members read the official summary and no draft.
    let owner_before = commands.read(owner, TOPIC).await.unwrap();
    let member_before = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(owner_before, member_before);
    assert!(owner_before.drafts.is_empty());
    assert_eq!(
        (
            owner_before.topic_version,
            owner_before.official_stream_version,
            owner_before.generated_version
        ),
        (4, 1, 0)
    );
    assert_eq!(owner_before.official.as_ref().unwrap().wording, WORDING);
    let other_before = commands.read(owner, OTHER_TOPIC).await.unwrap();
    assert!(other_before.official.is_none() && other_before.drafts.is_empty());

    // A malformed kind is refused before any port is touched; a request
    // from a non-member of the topic and a missing topic are the same error.
    let request = commands.request(COMMAND, &owner_before).await;
    let batches = observed.count();
    let mut bad = request.clone();
    bad.kind = "design".into();
    assert_eq!(
        commands.generate(None, member, bad).await,
        Err(WorkbenchError::Invalid(MessageCodeWire::UnknownDraftKind))
    );
    let mut missing = request.clone();
    missing.topic_id = Uuid::from_u128(0x7A0FE);
    assert_eq!(
        commands.generate(None, member, missing).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(observed.count(), batches);

    // The member generates the first draft.
    let judged = commands.snapshot().await;
    let ledger_before = replay(&p, "artifact_generated: before").await;
    let receipt = commands
        .generate(None, member, request.clone())
        .await
        .expect("artifact_generated: first draft");
    assert_eq!(receipt.version, 1);
    let candidate = observed.last();
    assert_eq!(candidate.events.len(), 1);
    assert_eq!(candidate.content_writes.len(), 1);
    assert!(candidate.attachment_writes.is_empty());
    assert_eq!(candidate.reservation_judged_at_micros, None);
    assert_eq!(
        candidate.topic_guard,
        Some(TopicSnapshotGuard::for_topic(
            TOPIC,
            judged.access.authorization_position
        ))
    );
    let recorded = &candidate.events[0];
    assert_eq!(recorded.header.stream_id, generated);
    assert_eq!(recorded.header.causation_id, fixture_uuid(COMMAND));
    assert_eq!(recorded.header.correlation_id, fixture_uuid(COMMAND));
    assert_eq!(recorded.header.actor, human(member).actor);
    assert_eq!(recorded.header.recorded_at, NOW_MICROS);
    assert_eq!(recorded.header.schema_version, 1);
    assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
    let draft = draft_of(recorded);
    assert_eq!(draft.topic_id, TOPIC);
    assert_eq!((draft.version, draft.generated_by), (1, member));
    assert_eq!(draft.generated_topic_version, 4);
    assert_eq!(
        (
            draft.official_version,
            draft.wording_version,
            draft.official_topic_version
        ),
        (1, 1, 4)
    );
    assert_eq!(candidate.content_writes[0].reference, draft.body);
    let official_event = p.reader.load_events(official).await.unwrap()[0]
        .header
        .event_id;
    assert_eq!(draft.official_event_id, official_event);
    assert_eq!(
        candidate.idempotency.result_bytes,
        br#"{"version":1}"#.to_vec()
    );
    assert_eq!(
        candidate.idempotency.key,
        IdempotencyKey {
            principal_id: member,
            command_type: "GenerateArtifact".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(COMMAND),
        }
    );
    assert_eq!(candidate.idempotency.request_digest, digest(4, 1, 0));
    let declared: BTreeMap<Uuid, u64> = candidate
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect();
    assert_eq!(declared.len(), candidate.expected_versions.len());
    assert_eq!(
        declared,
        BTreeMap::from([
            (TOPIC, 4),
            (official, 1),
            (generated, 0),
            (decision, 1),
            (PREMISE_P, 2),
            (PREMISE_Q, 1),
            (MATERIAL, 1),
        ])
    );

    // The one event is the whole ledger delta, the original body is kept
    // under its content reference and the draft event belongs to the topic.
    let ledger_after = replay(&p, "artifact_generated: after").await;
    assert_eq!(ledger_after.events.len(), ledger_before.events.len() + 1);
    assert_eq!(
        ledger_after.events[..ledger_before.events.len()],
        ledger_before.events[..]
    );
    let stored = p.reader.load_events(generated).await.unwrap();
    assert_eq!(stored.len(), 1);
    assert_eq!(draft_of(&stored[0]), draft);
    let body = p
        .content
        .get(&draft.body)
        .await
        .unwrap()
        .expect("artifact_generated: stored body");
    assert_eq!(body, candidate.content_writes[0].body);
    for expected in [
        "# PRD draft",
        "## Official decision",
        &format!("> {WORDING}"),
        &format!("- Official conditions:\n  > {CONDITIONS}"),
        &format!("- Official uncertainty:\n  > {UNCERTAINTY}"),
        &format!("- Condition [Conditional assumption]:\n  > {P_TEXT}\n  Stated condition:\n  > {P_CONDITION}"),
        &format!("  - Evidence: {MATERIAL_TITLE} (version 1)"),
        &format!("- Dependency (depth 1) [If premise]:\n  > {Q_TEXT}"),
        "- Product requirements: Unconfirmed",
    ] {
        assert!(body.contains(expected), "{LABEL}: body lacks {expected:?}");
    }
    assert!(!contains_uuid(&body));
    let after = commands.snapshot().await;
    assert_eq!(
        after.access.facts.version, 4,
        "generation never moves the topic"
    );
    assert!(after
        .events
        .iter()
        .any(|event| event.header.stream_id == generated));
    assert_eq!(
        p.reader.load_events(OTHER_TOPIC).await.unwrap(),
        other_events,
        "another topic is untouched"
    );
    assert_eq!(
        commands.read(owner, OTHER_TOPIC).await.unwrap(),
        other_before
    );

    // Both members read the same S-10.
    let owner_read = commands.read(owner, TOPIC).await.unwrap();
    let member_read = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(owner_read, member_read);
    let json = serde_json::to_string(&owner_read).unwrap();
    assert!(!contains_uuid(&json));
    assert_eq!(owner_read.generated_version, 1);
    assert_eq!(owner_read.drafts.len(), 1);
    assert_eq!(owner_read.drafts[0].standing, DraftStandingWire::Current);
    assert_eq!(owner_read.drafts[0].generated_by, MEMBER_HANDLE);
    assert_eq!(owner_read.drafts[0].body.as_deref(), Some(body.as_str()));
    transcript.push_str(&format!("{LABEL}: draft read {json}\n"));

    // A replay returns the same receipt and adds nothing; a different digest
    // under the same command id conflicts.
    let batches = observed.count();
    assert_eq!(
        commands
            .generate(None, member, request.clone())
            .await
            .unwrap(),
        receipt
    );
    assert_eq!(observed.count(), batches, "a replay commits nothing");
    assert_eq!(
        replay(&p, "artifact_generated: replay").await.events,
        ledger_after.events
    );
    assert_eq!(
        p.content.get(&draft.body).await.unwrap().as_deref(),
        Some(body.as_str())
    );
    let mut different = request.clone();
    different.generated_version = 1;
    assert_eq!(
        commands.generate(None, member, different).await,
        Err(WorkbenchError::Conflict)
    );
    // A stale view conflicts before any commit.
    let mut stale = commands.request(COMMAND + 1, &owner_read).await;
    for change in [
        |r: &mut GenerateArtifactRequest| r.topic_version -= 1,
        |r: &mut GenerateArtifactRequest| r.official_version += 1,
        |r: &mut GenerateArtifactRequest| r.generated_version -= 1,
    ] {
        change(&mut stale);
        assert_eq!(
            commands.generate(None, member, stale.clone()).await,
            Err(WorkbenchError::Conflict)
        );
        stale = commands.request(COMMAND + 1, &owner_read).await;
    }
    assert_eq!(observed.count(), batches);
    assert_eq!(
        replay(&p, "artifact_generated: stale").await.events,
        ledger_after.events
    );
    transcript.push_str(&format!(
        "{LABEL}: first draft v{} body_len {} declared {:?}\n",
        receipt.version,
        body.len(),
        declared.values().collect::<Vec<_>>()
    ));

    // A withdrawn input makes the stored draft unavailable with no body.
    compete(&p, owner, member, Competing::MaterialWithdrawal).await;
    for viewer in [owner, member] {
        let read = commands.read(viewer, TOPIC).await.unwrap();
        assert_eq!(read.drafts.len(), 1);
        assert_eq!(
            read.drafts[0].standing,
            DraftStandingWire::SourceUnavailable
        );
        assert_eq!(read.drafts[0].body, None);
        assert!(read.drafts[0].sections.is_empty());
        let json = serde_json::to_string(&read).unwrap();
        assert!(!contains_uuid(&json));
        assert!(!json.contains(MATERIAL_TITLE));
        transcript.push_str(&format!("{LABEL}: withdrawn read {json}\n"));
    }

    // After the member is removed the replay and the read are not found, and
    // the other member reads a former member.
    compete(&p, owner, member, Competing::MemberRemoval).await;
    assert_eq!(
        commands.generate(None, member, request).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        commands.read(member, TOPIC).await,
        Err(WorkbenchError::NotFound)
    );
    let after_removal = commands.read(owner, TOPIC).await.unwrap();
    assert_eq!(after_removal.drafts[0].generated_by, "a former member");
    assert!(!serde_json::to_string(&after_removal)
        .unwrap()
        .contains(MEMBER_HANDLE));

    // Anything committed after the judged snapshot conflicts, and leaves no
    // draft, body or receipt.
    for competing in [
        Competing::NewObjection,
        Competing::Reofficialization,
        Competing::MemberRemoval,
        Competing::MaterialWithdrawal,
    ] {
        let p = fixture(h, owner, member).await;
        let observed = ObservedCommit::new(p.commit.clone(), false);
        let commands = Commands {
            p: &p,
            commit: &observed,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        let read = commands.read(member, TOPIC).await.unwrap();
        let request = commands.request(COMMAND + 2, &read).await;
        let pinned = commands.snapshot().await;
        compete(&p, owner, member, competing).await;
        let ledger = replay(&p, "artifact_generated: raced").await;
        assert_eq!(
            commands
                .generate(Some(pinned), member, request.clone())
                .await,
            Err(WorkbenchError::Conflict),
            "{LABEL}: {competing:?}"
        );
        let attempted = observed.last();
        assert_eq!(
            replay(&p, "artifact_generated: raced").await.events,
            ledger.events,
            "{competing:?}: nothing written"
        );
        assert!(p.reader.load_events(generated).await.unwrap().is_empty());
        assert_eq!(
            p.content
                .get(&attempted.content_writes[0].reference)
                .await
                .unwrap(),
            None,
            "{competing:?}: no body"
        );
        assert!(
            p.commit
                .lookup_idempotent(
                    &attempted.idempotency.key,
                    attempted.idempotency.request_digest
                )
                .await
                .unwrap()
                .is_none(),
            "{competing:?}: no receipt"
        );
        transcript.push_str(&format!(
            "{LABEL}: after_judgement {competing:?} conflict\n"
        ));
    }

    // A fault at every stage leaves no body, event or receipt; the same batch
    // then commits once and its retry returns the same receipt.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = fixture(h, owner, member).await;
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let commands = Commands {
            p: &p,
            commit: &capture,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        let read = commands.read(owner, TOPIC).await.unwrap();
        let request = commands.request(COMMAND + 3, &read).await;
        assert!(matches!(
            commands.generate(None, member, request).await,
            Err(WorkbenchError::Unavailable)
        ));
        let candidate = capture.last();
        let before = replay(&p, "artifact_generated: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "{LABEL} fault_{stage:?}"
        );
        assert_eq!(
            replay(&p, "artifact_generated: rollback").await.events,
            before.events,
            "{LABEL} fault_{stage:?}: ledger rolls back"
        );
        assert!(p.reader.load_events(generated).await.unwrap().is_empty());
        assert_eq!(
            p.content
                .get(&candidate.content_writes[0].reference)
                .await
                .unwrap(),
            None,
            "{LABEL} fault_{stage:?}: no body"
        );
        assert!(
            p.commit
                .lookup_idempotent(
                    &candidate.idempotency.key,
                    candidate.idempotency.request_digest
                )
                .await
                .unwrap()
                .is_none(),
            "{LABEL} fault_{stage:?}: no receipt"
        );
        let recovered = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("artifact_generated: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("artifact_generated: retry"),
            recovered
        );
        assert_eq!(p.reader.load_events(generated).await.unwrap().len(), 1);
        transcript.push_str(&format!("{LABEL}: fault_{stage:?} rolled_back recovered\n"));
    }
}

const INVARIANT: Uuid = Uuid::from_u128(0x7A0A0);
const OTHER_INVARIANT: Uuid = Uuid::from_u128(0x7A0A1);
const CLAIM_R: Uuid = Uuid::from_u128(0x7A0A2);
const STATEMENT_ONE: Uuid = Uuid::from_u128(0x7A0A3);
const STATEMENT_TWO: Uuid = Uuid::from_u128(0x7A0A4);
const IMPACT_LABEL: &str = "artifact_impact";
const PREMISES_PART: &str = "Premises and evidence";
const DISSENT_PART: &str = "Open dissent and unresolved points";

/// Entry 2 over every backend: the invariant and the client statement
/// citation a draft recorded at generation, and what a later revision,
/// correction, supersession and the reconsideration the revision opened do to
/// the draft, on S-10 and S-09 alike. Reads write nothing; a draft recorded
/// before the impact lineage and an unavailable draft are judged without
/// inventing a link; a removed member gets the same `not found`.
pub(super) async fn artifact_impact(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let official = official_stream_id(TOPIC);
    let generated = generated_artifact_stream_id(TOPIC);
    let relay = crate::client_relay_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let ids = FakeId::new(0x7A900, 0x7A900);
    let p = fixture(h, owner, member).await;
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    let official_event = p.reader.load_events(official).await.unwrap()[0]
        .header
        .event_id;

    // Topic v5: invariant I proposed; claim R (a conditional assumption)
    // interprets client statement 1 at wording v1.
    let mut before = batch(
        owner,
        0x7A900,
        &[(TOPIC, 4, 1), (relay, 0, 1), (CLAIM_R, 0, 1)],
    );
    before.content_writes = vec![
        write(40, "Keep a rollback path"),
        write(41, "Safety review"),
        write(42, "Every pilot run"),
        write(43, "Roll out slowly"),
        write(44, "Client call"),
        write(45, "The rollout stays slow"),
    ];
    officialization_events(
        &mut before,
        vec![
            DomainEvent::TopicInvariantProposed(crate::TopicInvariantProposed {
                schema_version: 1,
                topic_id: TOPIC,
                invariant_id: INVARIANT,
                statement: reference(40),
                source: reference(41),
                applicability: reference(42),
                proposed_by: owner,
            }),
            DomainEvent::ClientRelay(crate::ClientRelayEvent::ClientStatementRecorded(
                crate::ClientStatementRecorded {
                    statement: 1,
                    statement_id: STATEMENT_ONE,
                    topic_id: TOPIC,
                    topic_version: 4,
                    kind: crate::ClientStatementKind::Opinion,
                    quote: reference(43),
                    speaker: reference(44),
                    channel: crate::ClientChannel::Meeting,
                    source_time_micros: 0,
                    recorder: owner,
                    changes: None,
                    supersedes: None,
                },
            )),
            DomainEvent::ClaimRecorded(crate::ClaimRecorded {
                schema_version: 1,
                proposal_origin: None,
                claim_id: CLAIM_R,
                topic_id: TOPIC,
                body: reference(45),
                form: crate::ContributionForm::Claim,
                state: crate::EpistemicState::ConditionalAssumption,
                evidence: Vec::new(),
                condition: None,
                scope: None,
                review_result: None,
                contributor: owner,
                interprets: Some(vec![crate::ClientStatementCitation {
                    statement_id: STATEMENT_ONE,
                    version: 1,
                }]),
            }),
        ],
    );
    p.commit
        .commit(before)
        .await
        .expect("artifact_impact: seed");

    // The member generates draft 1: it lists invariant I and the citation.
    let read = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(read.topic_version, 5);
    let request = commands.request(0x7A910, &read).await;
    let receipt = commands
        .generate(None, member, request)
        .await
        .expect("artifact_impact: draft 1");
    assert_eq!(receipt.version, 1);
    let candidate = observed.last();
    let declared: BTreeMap<Uuid, u64> = candidate
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect();
    assert_eq!(
        declared.get(&relay),
        Some(&1),
        "the cited statements' stream"
    );
    assert_eq!(declared.get(&TOPIC), Some(&5));
    let draft = draft_of(&candidate.events[0]).clone();
    // Copies of the entries' facts: nothing here borrows across an await.
    let facts_of = |source: crate::LineageSource| -> Vec<_> {
        draft
            .lineage
            .iter()
            .filter(|entry| entry.source == source)
            .map(|entry| {
                (
                    entry.source_id,
                    entry.related_id,
                    entry.version,
                    entry.section,
                )
            })
            .collect()
    };
    assert_eq!(
        facts_of(crate::LineageSource::Invariant),
        [(
            Some(INVARIANT),
            None,
            Some(1),
            crate::DraftSection::PremisesAndEvidence
        )]
    );
    assert_eq!(
        facts_of(crate::LineageSource::ClientCitation),
        [(
            Some(STATEMENT_ONE),
            Some(CLAIM_R),
            Some(1),
            crate::DraftSection::OpenDissent
        )]
    );
    assert_eq!(facts_of(crate::LineageSource::ImpactBasis).len(), 1);
    let body = p.content.get(&draft.body).await.unwrap().expect("body");
    assert!(body.contains("- Invariant 1 (version 1):\n  > Keep a rollback path\n"));
    assert!(body
        .contains("  - Cited client statement 1, wording v1 (cited by a claim; not verified)\n"));
    assert!(
        !body.contains("Roll out slowly"),
        "the statement text is never copied"
    );
    // The draft is part of the topic's workbench snapshot.
    assert!(commands
        .snapshot()
        .await
        .events
        .iter()
        .any(|recorded| matches!(
            &recorded.event,
            DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(stored))
                if stored.version == 1
        )));
    for viewer in [owner, member] {
        let read = commands.read(viewer, TOPIC).await.unwrap();
        assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
        assert!(read.drafts[0].impacts.is_empty());
        assert!(commands
            .review(viewer)
            .await
            .unwrap()
            .changes
            .iter()
            .all(|change| change.generated_drafts.is_empty()));
    }

    // Topic v6: I revised; the same batch opens reconsideration 1 of the
    // official record the draft used.
    let mut revision = batch(owner, 0x7A901, &[(TOPIC, 5, 1), (official, 1, 1)]);
    revision.content_writes = vec![
        write(46, "Keep a tested rollback path"),
        write(47, "Tests were added"),
    ];
    let revision_event = revision.events[0].header.event_id;
    officialization_events(
        &mut revision,
        vec![
            DomainEvent::TopicInvariantRevised(crate::TopicInvariantRevised {
                schema_version: 1,
                topic_id: TOPIC,
                invariant_id: INVARIANT,
                statement: reference(46),
                source: reference(41),
                applicability: reference(42),
                reason: reference(47),
                revised_by: owner,
            }),
            DomainEvent::Reconsideration(crate::ReconsiderationEvent::ReconsiderationOpened(
                crate::ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: TOPIC,
                    decision_id: decision_stream_id(TOPIC),
                    official_version: 1,
                    official_event_id: official_event,
                    agreed_topic_version: 4,
                    topic_version: 6,
                    causes: vec![crate::ChangeCause {
                        kind: crate::ChangeCauseKind::InvariantRevised,
                        target: crate::ChangeTarget::Invariant { id: INVARIANT },
                        event_id: revision_event,
                    }],
                },
            )),
        ],
    );
    p.commit
        .commit(revision)
        .await
        .expect("artifact_impact: revision");

    // The client statement is corrected (v2) and later superseded by
    // statement 2, both without a context carrier.
    let mut said = batch(owner, 0x7A902, &[(relay, 1, 2)]);
    said.content_writes = vec![write(48, "Roll out slowly, in two steps"), write(49, "Why")];
    officialization_events(
        &mut said,
        vec![
            DomainEvent::ClientRelay(crate::ClientRelayEvent::ClientStatementCorrected(
                crate::ClientStatementCorrected {
                    statement: 1,
                    statement_id: STATEMENT_ONE,
                    topic_id: TOPIC,
                    topic_version: 6,
                    version: 2,
                    quote: reference(48),
                    speaker: reference(44),
                    channel: crate::ClientChannel::Call,
                    source_time_micros: 0,
                    reason: reference(49),
                    corrected_by: owner,
                },
            )),
            DomainEvent::ClientRelay(crate::ClientRelayEvent::ClientStatementRecorded(
                crate::ClientStatementRecorded {
                    statement: 2,
                    statement_id: STATEMENT_TWO,
                    topic_id: TOPIC,
                    topic_version: 6,
                    kind: crate::ClientStatementKind::Opinion,
                    quote: reference(48),
                    speaker: reference(44),
                    channel: crate::ClientChannel::Meeting,
                    source_time_micros: 0,
                    recorder: owner,
                    changes: None,
                    supersedes: Some(1),
                },
            )),
        ],
    );
    p.commit
        .commit(said)
        .await
        .expect("artifact_impact: statements");

    // Topic v7 and v8: an invariant the draft never listed is proposed and
    // revised while reconsideration 1 is open.
    let mut later = batch(owner, 0x7A903, &[(TOPIC, 6, 2)]);
    later.content_writes = vec![
        write(50, "Spend at most the pilot budget"),
        write(51, "Spend at most half"),
        write(52, "Budget review"),
    ];
    officialization_events(
        &mut later,
        vec![
            DomainEvent::TopicInvariantProposed(crate::TopicInvariantProposed {
                schema_version: 1,
                topic_id: TOPIC,
                invariant_id: OTHER_INVARIANT,
                statement: reference(50),
                source: reference(41),
                applicability: reference(42),
                proposed_by: owner,
            }),
            DomainEvent::TopicInvariantRevised(crate::TopicInvariantRevised {
                schema_version: 1,
                topic_id: TOPIC,
                invariant_id: OTHER_INVARIANT,
                statement: reference(51),
                source: reference(41),
                applicability: reference(42),
                reason: reference(52),
                revised_by: owner,
            }),
        ],
    );
    p.commit
        .commit(later)
        .await
        .expect("artifact_impact: later invariant");

    // Both screens, both members: the same impacts in ledger order.
    let ledger_before_reads = replay(&p, "artifact_impact: before reads").await;
    let owner_read = commands.read(owner, TOPIC).await.unwrap();
    let member_read = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(owner_read, member_read);
    let shown = &owner_read.drafts[0];
    assert_eq!(shown.standing, DraftStandingWire::ReviewNeeded);
    let open = Some(ideapot_wire::artifact::ArtifactImpactReconsiderationWire {
        number: 1,
        status: ideapot_wire::artifact::ArtifactImpactReconsiderationStatusWire::Open,
    });
    let summary: Vec<(Option<String>, String, _, _)> = shown
        .impacts
        .iter()
        .map(|impact| {
            (
                impact.part.clone(),
                impact.cause.clone(),
                impact.reconsideration,
                impact.change_topic_version,
            )
        })
        .collect();
    assert_eq!(
        summary,
        [
            (
                Some(PREMISES_PART.to_owned()),
                "Invariant 1 was revised: version 1 → 2.".to_owned(),
                open,
                Some(6)
            ),
            (
                Some(DISSENT_PART.to_owned()),
                "Client statement 1 was corrected: wording version 1 → 2.".to_owned(),
                None,
                None
            ),
            (
                Some(DISSENT_PART.to_owned()),
                "Client statement 1 was superseded by statement 2.".to_owned(),
                None,
                None
            ),
            (
                None,
                "Invariant “Spend at most half” was revised to v2".to_owned(),
                open,
                Some(8)
            ),
        ]
    );
    for impact in &shown.impacts {
        assert_eq!(
            (
                impact.draft_version,
                impact.official_version,
                impact.generated_topic_version,
                impact.current_topic_version
            ),
            (1, 1, 5, 8)
        );
    }
    let owner_review = commands.review(owner).await.unwrap();
    let member_review = commands.review(member).await.unwrap();
    for change in &owner_review.changes {
        let expected: Vec<_> = shown
            .impacts
            .iter()
            .filter(|impact| impact.change_topic_version == Some(change.topic_version))
            .cloned()
            .collect();
        assert_eq!(
            change.generated_drafts, expected,
            "S-09 row v{}",
            change.topic_version
        );
    }
    assert_eq!(
        owner_review
            .changes
            .iter()
            .map(|change| change.generated_drafts.len())
            .sum::<usize>(),
        2,
        "only the changes with a recorded S-09 row appear there"
    );
    assert_eq!(
        owner_review
            .changes
            .iter()
            .map(|change| &change.generated_drafts)
            .collect::<Vec<_>>(),
        member_review
            .changes
            .iter()
            .map(|change| &change.generated_drafts)
            .collect::<Vec<_>>()
    );
    assert!(owner_review
        .changes
        .iter()
        .all(|change| change.artifacts.is_empty()));
    assert!(!contains_uuid(&serde_json::to_string(&owner_read).unwrap()));
    let ledger_after_reads = replay(&p, "artifact_impact: after reads").await;
    assert_eq!(
        ledger_after_reads.events, ledger_before_reads.events,
        "reads write nothing"
    );
    transcript.push_str(&format!(
        "{IMPACT_LABEL}: impacts {}\n",
        serde_json::to_string(&shown.impacts).unwrap()
    ));

    // A draft recorded before the impact lineage keeps its bytes and is
    // judged without the entries it never had: current, no impact.
    let mut old = batch(owner, 0x7A904, &[(generated, 1, 1)]);
    old.content_writes = vec![write(53, "Earlier-format draft")];
    let mut earlier = draft.clone();
    earlier.version = 2;
    earlier.generated_topic_version = 8;
    earlier.body = reference(53);
    earlier.lineage.retain(|entry| {
        !matches!(
            entry.source,
            crate::LineageSource::ImpactBasis
                | crate::LineageSource::Invariant
                | crate::LineageSource::ClientCitation
        )
    });
    officialization_events(
        &mut old,
        vec![DomainEvent::GeneratedArtifact(
            GeneratedArtifactEvent::DraftGenerated(earlier),
        )],
    );
    p.commit
        .commit(old)
        .await
        .expect("artifact_impact: earlier draft");
    let read = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(
        read.drafts
            .iter()
            .map(|draft| (draft.version, draft.standing, draft.impacts.len()))
            .collect::<Vec<_>>(),
        [
            (2, DraftStandingWire::Current, 0),
            (1, DraftStandingWire::ReviewNeeded, 4)
        ]
    );
    assert!(commands
        .review(member)
        .await
        .unwrap()
        .changes
        .iter()
        .flat_map(|change| &change.generated_drafts)
        .all(|impact| impact.draft_version == 1));

    // The evidence both drafts use is withdrawn: nothing of either draft or
    // its impacts is shown; another topic stays unaffected.
    let mut withdraw = batch(owner, 0x7A905, &[(MATERIAL, 1, 1)]);
    withdraw.content_writes = vec![write(54, "Wrong file")];
    officialization_events(
        &mut withdraw,
        vec![DomainEvent::MaterialWithdrawn(crate::MaterialWithdrawn {
            schema_version: 1,
            material_id: MATERIAL,
            topic_id: TOPIC,
            withdrawn_by: owner,
            reason: reference(54),
        })],
    );
    p.commit
        .commit(withdraw)
        .await
        .expect("artifact_impact: withdraw");
    for viewer in [owner, member] {
        let read = commands.read(viewer, TOPIC).await.unwrap();
        for draft in &read.drafts {
            assert_eq!(draft.standing, DraftStandingWire::SourceUnavailable);
            assert!(draft.impacts.is_empty() && draft.sections.is_empty() && draft.body.is_none());
        }
        assert!(commands
            .review(viewer)
            .await
            .unwrap()
            .changes
            .iter()
            .all(|change| change.generated_drafts.is_empty()));
    }

    // A removed member gets the same `not found` as a stranger on both.
    let mut removal = batch(owner, 0x7A906, &[(TOPIC, 8, 1)]);
    officialization_events(
        &mut removal,
        vec![DomainEvent::TopicMemberRemoved(crate::TopicMemberRemoved {
            schema_version: 1,
            topic_id: TOPIC,
            member_id: member,
        })],
    );
    p.commit
        .commit(removal)
        .await
        .expect("artifact_impact: removal");
    let stranger = Uuid::from_u128(0x7A0FF);
    for viewer in [member, stranger] {
        assert_eq!(
            commands.read(viewer, TOPIC).await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(commands.review(viewer).await, Err(WorkbenchError::NotFound));
    }
    transcript.push_str(&format!("{IMPACT_LABEL}: unavailable and removed ok\n"));
}

const OBJECTION_TWO: Uuid = Uuid::from_u128(0x7A0B0);
const LATE_MATERIAL: Uuid = Uuid::from_u128(0x7A0B1);
const UPDATE_LABEL: &str = "artifact_update";
const UPDATE_COMMAND: u128 = 0x7A741;
const MARK_COMMAND: u128 = 0x7A751;
const DISSENT_HEADING: &str = "## Open dissent and unresolved points\n\n";

impl Commands<'_> {
    async fn update(
        &self,
        pinned: Option<WorkbenchSnapshot>,
        who: Uuid,
        request: UpdateArtifactRequest,
    ) -> Result<UpdateArtifactReceipt, WorkbenchError> {
        let reads = self.named(pinned);
        update_artifact(
            &ArtifactPorts {
                commit: self.commit,
                reads: &reads,
                content: self.p.content.as_ref(),
                ids: self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            request,
        )
        .await
    }

    async fn mark(
        &self,
        pinned: Option<WorkbenchSnapshot>,
        who: Uuid,
        request: MarkArtifactRequest,
    ) -> Result<MarkArtifactReceipt, WorkbenchError> {
        let reads = self.named(pinned);
        mark_artifact_official(
            &ArtifactPorts {
                commit: self.commit,
                reads: &reads,
                content: self.p.content.as_ref(),
                ids: self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            request,
        )
        .await
    }

    /// The update request of a member who just read the S-10 view.
    fn update_request(&self, command: u128, read: &ArtifactsWire) -> UpdateArtifactRequest {
        UpdateArtifactRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(command),
            kind: "prd".into(),
            base_version: read.drafts.first().map_or(0, |draft| draft.version),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        }
    }

    fn mark_request(&self, command: u128, read: &ArtifactsWire) -> MarkArtifactRequest {
        MarkArtifactRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(command),
            kind: "prd".into(),
            version: read.drafts.first().map_or(0, |draft| draft.version),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        }
    }
}

/// Independent oracle of the update and mark digest bytes.
fn command_digest(version_label: &str, numbers: [u64; 4]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    lp(&mut hasher, version_label);
    hasher.update(TOPIC.as_bytes());
    for number in numbers {
        hasher.update(number.to_be_bytes());
    }
    hasher.finalize().into()
}

/// A competing commit that only the update and mark scenarios use: a second
/// public objection and a material no claim cites.
async fn compete_more(p: &PersistencePorts, owner: Uuid, member: Uuid, late_material: bool) {
    let (mut candidate, event, write_reason) = if late_material {
        (
            batch(owner, 0x7A064, &[(LATE_MATERIAL, 0, 1)]),
            DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                schema_version: 1,
                material_id: LATE_MATERIAL,
                topic_id: TOPIC,
                title: reference(22),
                body: reference(23),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: crate::MaterialAudience::TopicMembers,
                registered_by: owner,
                attachment: None,
                offline: None,
                connector: None,
            }),
            vec![write(22, "Late notes"), write(23, "Late body")],
        )
    } else {
        (
            batch(member, 0x7A065, &[(OBJECTION_TWO, 0, 1)]),
            DomainEvent::ObjectionRaised(crate::ObjectionRaised {
                schema_version: 1,
                objection_id: OBJECTION_TWO,
                topic_id: TOPIC,
                claim_id: PREMISE_P,
                claim_version: 1,
                cited_evidence: None,
                reason: reference(24),
                raised_by: member,
            }),
            vec![write(24, "Second objection reason")],
        )
    };
    candidate.content_writes = write_reason;
    officialization_events(&mut candidate, vec![event]);
    candidate.events[0].header.recorded_at = NOW_MICROS - 400_000;
    p.commit
        .commit(candidate)
        .await
        .unwrap_or_else(|error| panic!("{UPDATE_LABEL}: more competing: {error:?}"));
}

/// Draft 1 generated by the member, then the member's public objection to
/// claim Q: the draft needs review in its open-points part only.
async fn objected(
    commands: &Commands<'_>,
    p: &PersistencePorts,
    owner: Uuid,
    member: Uuid,
    base_command: u128,
) {
    let read = commands.read(member, TOPIC).await.unwrap();
    let request = commands.request(base_command, &read).await;
    commands
        .generate(None, member, request)
        .await
        .expect("artifact_update: draft 1");
    compete(p, owner, member, Competing::NewObjection).await;
}

fn regenerated_of(recorded: &RecordedDomainEvent) -> &crate::DraftPartsRegenerated {
    match &recorded.event {
        DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftPartsRegenerated(event)) => {
            event
        }
        other => panic!("{UPDATE_LABEL}: not a regeneration: {other:?}"),
    }
}

/// Epic 7 entry 3 over every backend: the partial update of the newest draft
/// and the official-artifact mark. The update renders only the part the
/// current input reaches and keeps every other part byte for byte with its
/// own basis; both commands authorize the member before a replay, declare the
/// topic, official, generated and source streams and the topic-wide guard,
/// and roll back whole on a conflict or a fault.
pub(super) async fn artifact_update(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let official = official_stream_id(TOPIC);
    let decision = decision_stream_id(TOPIC);
    let generated = generated_artifact_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let ids = FakeId::new(0x7AA00, 0x7AA00);

    let p = fixture(h, owner, member).await;
    let other_events = {
        let mut other = batch(owner, 0x7A052, &[(OTHER_TOPIC, 0, 1)]);
        other.content_writes = vec![write(30, "Other topic"), write(31, "Other purpose")];
        officialization_events(
            &mut other,
            vec![DomainEvent::TopicOpened(crate::decide_open_topic(
                crate::OpenTopic {
                    topic_id: OTHER_TOPIC,
                    owner_id: owner,
                    title: reference(30),
                    purpose: reference(31),
                },
            ))],
        );
        p.commit
            .commit(other)
            .await
            .expect("artifact_update: other topic");
        p.reader.load_events(OTHER_TOPIC).await.unwrap()
    };
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };

    // Nothing to update before there is a draft: a definite refusal, no write.
    let read = commands.read(member, TOPIC).await.unwrap();
    let ledger = replay(&p, "artifact_update: empty").await;
    assert!(matches!(
        commands
            .update(None, member, commands.update_request(UPDATE_COMMAND, &read))
            .await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert!(matches!(
        commands
            .mark(None, member, commands.mark_request(MARK_COMMAND, &read))
            .await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(
        replay(&p, "artifact_update: empty").await.events,
        ledger.events
    );

    objected(&commands, &p, owner, member, UPDATE_COMMAND - 1).await;
    let first_body = {
        let events = p.reader.load_events(generated).await.unwrap();
        p.content
            .get(&draft_of(&events[0]).body)
            .await
            .unwrap()
            .expect("artifact_update: draft 1 body")
    };
    let read = commands.read(owner, TOPIC).await.unwrap();
    assert_eq!(read.drafts.len(), 1);
    assert_eq!(read.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    let pending = read.drafts[0].pending.as_ref().expect("pending part");
    assert_eq!(
        pending
            .parts
            .iter()
            .map(|part| part.heading.as_str())
            .collect::<Vec<_>>(),
        [DISSENT_PART]
    );
    assert!(!pending.undetermined);
    // A mark of a version the input changed is refused, and so is an update
    // by someone who is not a member, and neither writes.
    let ledger = replay(&p, "artifact_update: refused").await;
    assert!(matches!(
        commands
            .mark(None, owner, commands.mark_request(MARK_COMMAND, &read))
            .await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(
        commands
            .update(
                None,
                Uuid::from_u128(0x7A0FF),
                commands.update_request(UPDATE_COMMAND, &read)
            )
            .await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        replay(&p, "artifact_update: refused").await.events,
        ledger.events
    );

    // The owner updates the draft.
    let judged = commands.snapshot().await;
    let ledger_before = replay(&p, "artifact_update: before").await;
    let request = commands.update_request(UPDATE_COMMAND, &read);
    let receipt = commands
        .update(None, owner, request.clone())
        .await
        .expect("artifact_update: update");
    assert_eq!(receipt.version, 2);
    let candidate = observed.last();
    assert_eq!(candidate.events.len(), 1);
    assert_eq!(candidate.content_writes.len(), 1);
    assert!(candidate.attachment_writes.is_empty());
    assert_eq!(candidate.reservation_judged_at_micros, None);
    assert_eq!(
        candidate.topic_guard,
        Some(TopicSnapshotGuard::for_topic(
            TOPIC,
            judged.access.authorization_position
        ))
    );
    let recorded = &candidate.events[0];
    assert_eq!(recorded.header.stream_id, generated);
    assert_eq!(recorded.header.causation_id, fixture_uuid(UPDATE_COMMAND));
    assert_eq!(recorded.header.actor, human(owner).actor);
    assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
    let regenerated = regenerated_of(recorded);
    assert_eq!((regenerated.version, regenerated.base_version), (2, 1));
    assert_eq!(regenerated.regenerated_by, owner);
    assert_eq!(regenerated.generated_topic_version, 4);
    assert_eq!(
        regenerated
            .parts
            .iter()
            .map(|part| part.basis.rendered_version)
            .collect::<Vec<_>>(),
        [1, 1, 1, 2, 1]
    );
    assert_eq!(
        regenerated
            .causes
            .iter()
            .map(|cause| cause.section)
            .collect::<Vec<_>>(),
        [crate::DraftSection::OpenDissent]
    );
    assert_eq!(candidate.content_writes[0].reference, regenerated.body);
    assert_eq!(
        candidate.idempotency.result_bytes,
        br#"{"version":2}"#.to_vec()
    );
    assert_eq!(
        candidate.idempotency.key,
        IdempotencyKey {
            principal_id: owner,
            command_type: "UpdateArtifact".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(UPDATE_COMMAND),
        }
    );
    assert_eq!(
        candidate.idempotency.request_digest,
        command_digest("artifact-update-v1", [1, 4, 1, 1])
    );
    let declared: BTreeMap<Uuid, u64> = candidate
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect();
    assert_eq!(declared.len(), candidate.expected_versions.len());
    assert_eq!(
        declared,
        BTreeMap::from([
            (TOPIC, 4),
            (official, 1),
            (generated, 1),
            (decision, 1),
            (PREMISE_P, 2),
            (PREMISE_Q, 1),
            (MATERIAL, 1),
            (OBJECTION, 1),
        ])
    );
    // The one event is the whole ledger delta; draft 1's text is untouched
    // and draft 2 differs from it in the open-points part only.
    let ledger_after = replay(&p, "artifact_update: after").await;
    assert_eq!(ledger_after.events.len(), ledger_before.events.len() + 1);
    assert_eq!(
        ledger_after.events[..ledger_before.events.len()],
        ledger_before.events[..]
    );
    let stored = p.reader.load_events(generated).await.unwrap();
    assert_eq!(stored.len(), 2);
    assert_eq!(regenerated_of(&stored[1]), regenerated);
    let first_ref = draft_of(&stored[0]).body.clone();
    assert_eq!(
        p.content.get(&first_ref).await.unwrap().as_deref(),
        Some(first_body.as_str())
    );
    let second_body = p
        .content
        .get(&regenerated.body)
        .await
        .unwrap()
        .expect("artifact_update: draft 2 body");
    assert_eq!(second_body, candidate.content_writes[0].body);
    let split = |body: &str| {
        let at = body.find(DISSENT_HEADING).expect("the open-points heading");
        let end = body[at..]
            .find("\n## Unconfirmed")
            .map(|offset| at + offset + 1);
        (
            body[..at].to_owned(),
            body[at..end.unwrap()].to_owned(),
            body[end.unwrap()..].to_owned(),
        )
    };
    let (head_one, dissent_one, tail_one) = split(&first_body);
    let (head_two, dissent_two, tail_two) = split(&second_body);
    assert_eq!(
        (head_one, tail_one),
        (head_two, tail_two),
        "unreached parts keep their bytes"
    );
    assert_ne!(dissent_one, dissent_two);
    assert!(dissent_two.contains("- Objection [Under review] to the claim:"));
    assert!(!contains_uuid(&second_body));
    assert!(!second_body.contains("Late objection reason"));
    assert_eq!(
        p.reader.load_events(OTHER_TOPIC).await.unwrap(),
        other_events,
        "another topic is untouched"
    );

    // Both members read the same two drafts; the new one is current and
    // carries the comparison, each part its own basis.
    let owner_read = commands.read(owner, TOPIC).await.unwrap();
    let member_read = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(owner_read, member_read);
    let json = serde_json::to_string(&owner_read).unwrap();
    assert!(!contains_uuid(&json));
    assert!(!json.contains("Late objection reason"));
    assert_eq!(owner_read.generated_version, 2);
    let [newest, base] = owner_read.drafts.as_slice() else {
        panic!("{UPDATE_LABEL}: two drafts")
    };
    assert_eq!(newest.standing, DraftStandingWire::Current);
    assert_eq!(newest.generated_by, OWNER_HANDLE);
    assert_eq!(newest.body.as_deref(), Some(second_body.as_str()));
    assert_eq!(base.body.as_deref(), Some(first_body.as_str()));
    assert!(base.superseded && !newest.superseded);
    assert!(newest.pending.is_none());
    let update = newest.update.as_ref().expect("the comparison");
    assert_eq!((update.base_version, update.diff_hidden), (1, false));
    assert_eq!(
        update.parts[3].before.as_deref(),
        Some(dissent_one.as_str())
    );
    assert_eq!(update.parts[3].after.as_deref(), Some(dissent_two.as_str()));
    assert!(update.parts[3].regenerated && update.parts[3].changed);
    assert!(update
        .parts
        .iter()
        .enumerate()
        .all(|(index, part)| index == 3 || !part.regenerated));
    transcript.push_str(&format!("{UPDATE_LABEL}: update read {json}\n"));

    // A replay returns the receipt and adds nothing; another request under
    // the same command id conflicts; a stale base conflicts.
    let batches = observed.count();
    assert_eq!(
        commands.update(None, owner, request.clone()).await.unwrap(),
        receipt
    );
    assert_eq!(observed.count(), batches, "a replay commits nothing");
    let mut different = request.clone();
    different.generated_version = 2;
    assert_eq!(
        commands.update(None, owner, different).await,
        Err(WorkbenchError::Conflict)
    );
    let stale = commands.update_request(UPDATE_COMMAND + 1, &read);
    assert_eq!(
        commands.update(None, member, stale).await,
        Err(WorkbenchError::Conflict)
    );
    // Nothing is left to update, and the member marks the current version.
    let nothing = commands.update_request(UPDATE_COMMAND + 2, &owner_read);
    assert!(matches!(
        commands.update(None, member, nothing).await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(observed.count(), batches);

    let mark_judged = commands.snapshot().await;
    let mark_request = commands.mark_request(MARK_COMMAND, &owner_read);
    let mark_receipt = commands
        .mark(None, member, mark_request.clone())
        .await
        .expect("artifact_update: mark");
    assert_eq!(mark_receipt.version, 2);
    let candidate = observed.last();
    assert_eq!(candidate.events.len(), 1);
    assert!(candidate.content_writes.is_empty());
    assert_eq!(
        candidate.topic_guard,
        Some(TopicSnapshotGuard::for_topic(
            TOPIC,
            mark_judged.access.authorization_position
        ))
    );
    let recorded = &candidate.events[0];
    assert_eq!(recorded.header.stream_id, generated);
    assert_eq!(recorded.header.actor, human(member).actor);
    assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
    let DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::ArtifactVersionOfficialMarked(
        marked,
    )) = &recorded.event
    else {
        panic!("{UPDATE_LABEL}: not a mark")
    };
    assert_eq!((marked.version, marked.marked_by), (2, member));
    assert_eq!(
        candidate.idempotency.key,
        IdempotencyKey {
            principal_id: member,
            command_type: "MarkArtifactOfficial".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(MARK_COMMAND),
        }
    );
    assert_eq!(
        candidate.idempotency.request_digest,
        command_digest("artifact-mark-v1", [2, 4, 1, 2])
    );
    let declared: BTreeMap<Uuid, u64> = candidate
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect();
    assert_eq!(declared[&generated], 2);
    assert_eq!(declared[&TOPIC], 4);
    assert_eq!(declared[&official], 1);
    for viewer in [owner, member] {
        let read = commands.read(viewer, TOPIC).await.unwrap();
        assert_eq!(read.generated_version, 3, "the mark is a stream event");
        assert_eq!(read.drafts.len(), 2, "the mark is no version");
        assert_eq!(read.drafts[0].status, ArtifactStatusWire::OfficialMarked);
        assert_eq!(
            read.drafts[0].mark.as_ref().unwrap().marked_by,
            MEMBER_HANDLE
        );
        assert_eq!(read.drafts[0].standing, DraftStandingWire::Current);
        assert_eq!(read.drafts[1].status, ArtifactStatusWire::Draft);
        assert!(!contains_uuid(&serde_json::to_string(&read).unwrap()));
    }
    // The mark's replay returns the receipt; a new command id is a clear
    // no-op refusal.
    let batches = observed.count();
    assert_eq!(
        commands.mark(None, member, mark_request).await.unwrap(),
        mark_receipt
    );
    let again = commands.mark_request(
        MARK_COMMAND + 1,
        &commands.read(owner, TOPIC).await.unwrap(),
    );
    assert!(matches!(
        commands.mark(None, owner, again).await,
        Err(WorkbenchError::Invalid(_))
    ));
    assert_eq!(observed.count(), batches);
    // The decision and the official record are untouched by both commands.
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 1);
    assert_eq!(p.reader.load_events(decision).await.unwrap().len(), 1);
    transcript.push_str(&format!(
        "{UPDATE_LABEL}: update v{} mark v{} body_len {}\n",
        receipt.version,
        mark_receipt.version,
        second_body.len()
    ));

    // The input changes again after the mark: the mark stays a fact beside
    // the review, and an update makes a newer draft that leaves the marked
    // version marked and superseded.
    compete_more(&p, owner, member, false).await;
    let changed = commands.read(owner, TOPIC).await.unwrap();
    assert_eq!(changed.drafts[0].status, ArtifactStatusWire::OfficialMarked);
    assert_eq!(changed.drafts[0].standing, DraftStandingWire::ReviewNeeded);
    let third = commands
        .update(
            None,
            owner,
            commands.update_request(UPDATE_COMMAND + 3, &changed),
        )
        .await
        .expect("artifact_update: update after the mark");
    assert_eq!(third.version, 3);
    let continued = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(continued.drafts.len(), 3);
    assert_eq!(continued.drafts[0].status, ArtifactStatusWire::Draft);
    assert!(!continued.drafts[0].superseded && continued.drafts[0].mark.is_none());
    assert_eq!(
        continued.drafts[1].status,
        ArtifactStatusWire::OfficialMarked
    );
    assert!(continued.drafts[1].superseded);
    assert_eq!(
        continued.drafts[1].mark.as_ref().unwrap().marked_by,
        MEMBER_HANDLE
    );

    // After the member is removed, the member's replays are not found.
    compete(&p, owner, member, Competing::MemberRemoval).await;
    assert_eq!(
        commands
            .mark(
                None,
                member,
                commands.mark_request(MARK_COMMAND, &owner_read)
            )
            .await,
        Err(WorkbenchError::NotFound)
    );
    let after_removal = commands.read(owner, TOPIC).await.unwrap();
    assert_eq!(
        after_removal.drafts[1].mark.as_ref().unwrap().marked_by,
        "a former member"
    );

    // Anything committed after the judged snapshot conflicts: the update and
    // the mark leave no event, body or receipt.
    for (mark, competing) in [
        (false, Some(Competing::Reofficialization)),
        (false, Some(Competing::MemberRemoval)),
        (false, Some(Competing::MaterialWithdrawal)),
        (false, None),
        (true, Some(Competing::NewObjection)),
        (true, Some(Competing::Reofficialization)),
        (true, Some(Competing::MemberRemoval)),
        (true, Some(Competing::MaterialWithdrawal)),
        (true, None),
    ] {
        let p = fixture(h, owner, member).await;
        let observed = ObservedCommit::new(p.commit.clone(), false);
        let commands = Commands {
            p: &p,
            commit: &observed,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        if mark {
            let read = commands.read(member, TOPIC).await.unwrap();
            let request = commands.request(COMMAND + 10, &read).await;
            commands.generate(None, member, request).await.unwrap();
        } else {
            objected(&commands, &p, owner, member, COMMAND + 10).await;
        }
        let read = commands.read(owner, TOPIC).await.unwrap();
        let pinned = commands.snapshot().await;
        match competing {
            Some(competing) => compete(&p, owner, member, competing).await,
            None => compete_more(&p, owner, member, true).await,
        }
        let ledger = replay(&p, "artifact_update: raced").await;
        let outcome = if mark {
            commands
                .mark(
                    Some(pinned),
                    owner,
                    commands.mark_request(MARK_COMMAND + 20, &read),
                )
                .await
                .map(|_| ())
        } else {
            commands
                .update(
                    Some(pinned),
                    owner,
                    commands.update_request(UPDATE_COMMAND + 20, &read),
                )
                .await
                .map(|_| ())
        };
        assert_eq!(
            outcome,
            Err(WorkbenchError::Conflict),
            "{UPDATE_LABEL}: mark {mark} {competing:?}"
        );
        let attempted = observed.last();
        assert_eq!(
            replay(&p, "artifact_update: raced").await.events,
            ledger.events,
            "{competing:?}: nothing written"
        );
        let drafts_only = p.reader.load_events(generated).await.unwrap();
        assert_eq!(
            drafts_only.len(),
            1,
            "{competing:?}: the draft stream is unchanged"
        );
        for write in &attempted.content_writes {
            assert_eq!(
                p.content.get(&write.reference).await.unwrap(),
                None,
                "{competing:?}: no body"
            );
        }
        assert!(
            p.commit
                .lookup_idempotent(
                    &attempted.idempotency.key,
                    attempted.idempotency.request_digest
                )
                .await
                .unwrap()
                .is_none(),
            "{competing:?}: no receipt"
        );
        transcript.push_str(&format!(
            "{UPDATE_LABEL}: after_judgement mark {mark} {competing:?} conflict\n"
        ));
    }
    // A second objection by the member after the judgement also conflicts.
    {
        let p = fixture(h, owner, member).await;
        let observed = ObservedCommit::new(p.commit.clone(), false);
        let commands = Commands {
            p: &p,
            commit: &observed,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        objected(&commands, &p, owner, member, COMMAND + 11).await;
        let read = commands.read(owner, TOPIC).await.unwrap();
        let pinned = commands.snapshot().await;
        compete_more(&p, owner, member, false).await;
        assert_eq!(
            commands
                .update(
                    Some(pinned),
                    owner,
                    commands.update_request(UPDATE_COMMAND + 21, &read)
                )
                .await,
            Err(WorkbenchError::Conflict)
        );
    }

    // A fault at every stage leaves no body, event or receipt; the same batch
    // then commits once and its retry returns the same receipt.
    for (mark, stage) in [false, true].into_iter().flat_map(|mark| {
        [
            CommitStage::ContentWrite,
            CommitStage::AfterFirstEvent,
            CommitStage::ProjectionUpdate,
            CommitStage::IdempotencyRecord,
            CommitStage::TransactionCommit,
        ]
        .into_iter()
        .filter(move |stage| !(mark && *stage == CommitStage::ContentWrite))
        .map(move |stage| (mark, stage))
    }) {
        let p = fixture(h, owner, member).await;
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let commands = Commands {
            p: &p,
            commit: &capture,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        // The setup commits for real; only the command's batch is captured.
        let real = ObservedCommit::new(p.commit.clone(), false);
        let setup = Commands {
            p: &p,
            commit: &real,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        if mark {
            let read = setup.read(member, TOPIC).await.unwrap();
            let request = setup.request(COMMAND + 12, &read).await;
            setup.generate(None, member, request).await.unwrap();
        } else {
            objected(&setup, &p, owner, member, COMMAND + 12).await;
        }
        let read = commands.read(owner, TOPIC).await.unwrap();
        let outcome = if mark {
            commands
                .mark(None, owner, commands.mark_request(MARK_COMMAND + 30, &read))
                .await
                .map(|_| ())
        } else {
            commands
                .update(
                    None,
                    owner,
                    commands.update_request(UPDATE_COMMAND + 30, &read),
                )
                .await
                .map(|_| ())
        };
        assert!(matches!(outcome, Err(WorkbenchError::Unavailable)));
        let candidate = capture.last();
        let before = replay(&p, "artifact_update: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "{UPDATE_LABEL} mark {mark} fault_{stage:?}"
        );
        assert_eq!(
            replay(&p, "artifact_update: rollback").await.events,
            before.events,
            "{UPDATE_LABEL} mark {mark} fault_{stage:?}: ledger rolls back"
        );
        assert_eq!(p.reader.load_events(generated).await.unwrap().len(), 1);
        for write in &candidate.content_writes {
            assert_eq!(
                p.content.get(&write.reference).await.unwrap(),
                None,
                "{UPDATE_LABEL} mark {mark} fault_{stage:?}: no body"
            );
        }
        assert!(
            p.commit
                .lookup_idempotent(
                    &candidate.idempotency.key,
                    candidate.idempotency.request_digest
                )
                .await
                .unwrap()
                .is_none(),
            "{UPDATE_LABEL} mark {mark} fault_{stage:?}: no receipt"
        );
        let recovered = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("artifact_update: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("artifact_update: retry"),
            recovered
        );
        assert_eq!(p.reader.load_events(generated).await.unwrap().len(), 2);
        transcript.push_str(&format!(
            "{UPDATE_LABEL}: mark {mark} fault_{stage:?} rolled_back recovered\n"
        ));
    }
}

const TEMPLATES_LABEL: &str = "artifact_templates";
const TEMPLATES_COMMAND: u128 = 0x7A761;
/// Request text, label and the first purpose item of each kind's
/// `Unconfirmed` part, written out independently of the renderer.
const KINDS: [(&str, &str, &str); 5] = [
    ("prd", "PRD", "Product requirements"),
    ("ux", "UX", "Users and context of use"),
    (
        "architecture",
        "Architecture",
        "System boundaries and components",
    ),
    ("epic", "Epic", "Goals and scope"),
    ("story", "Story", "Users and needs"),
];

impl Commands<'_> {
    fn request_of(
        &self,
        command: u128,
        read: &ArtifactsWire,
        kind: &str,
    ) -> GenerateArtifactRequest {
        GenerateArtifactRequest {
            topic_id: TOPIC,
            command_id: fixture_uuid(command),
            kind: kind.into(),
            topic_version: read.topic_version,
            official_version: read.official_stream_version,
            generated_version: read.generated_version,
        }
    }

    /// The update request of a member who read the newest draft of `label`.
    fn update_request_for(
        &self,
        command: u128,
        read: &ArtifactsWire,
        kind: &str,
        label: &str,
    ) -> UpdateArtifactRequest {
        UpdateArtifactRequest {
            kind: kind.into(),
            base_version: newest_version(read, label),
            ..self.update_request(command, read)
        }
    }

    fn mark_request_for(
        &self,
        command: u128,
        read: &ArtifactsWire,
        kind: &str,
        label: &str,
    ) -> MarkArtifactRequest {
        MarkArtifactRequest {
            kind: kind.into(),
            version: newest_version(read, label),
            ..self.mark_request(command, read)
        }
    }
}

/// The number of the newest draft of the kind `label` names.
fn newest_version(read: &ArtifactsWire, label: &str) -> u64 {
    read.drafts
        .iter()
        .find(|draft| draft.kind == label && !draft.superseded)
        .map_or(0, |draft| draft.version)
}

/// The sections of a stored draft body, split at its fixed headings.
fn sections_of(body: &str) -> Vec<String> {
    body.split("\n## ").skip(1).map(str::to_owned).collect()
}

/// Independent oracle of the update and mark digest bytes of a kind: a PRD
/// hashes the earlier layout, any other kind appends its request text.
fn kind_command_digest(version_label: &str, numbers: [u64; 4], kind: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    lp(&mut hasher, version_label);
    hasher.update(TOPIC.as_bytes());
    for number in numbers {
        hasher.update(number.to_be_bytes());
    }
    if kind != "prd" {
        lp(&mut hasher, kind);
    }
    hasher.finalize().into()
}

/// Epic 7 entry 4 over every backend: PRD, UX, Architecture, Epic and Story
/// drafts of one topic share the generated stream and are identified by
/// `(kind, version)`. Each selection writes only its own kind; the numbers
/// count per kind; a replay, a digest, an update, a mark and a conflict
/// belong to their kind; other kinds' writes only conflict through the
/// stream's expected version; a withdrawn input and a removed member behave
/// for every kind.
pub(super) async fn artifact_templates(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let generated = generated_artifact_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let ids = FakeId::new(0x7AC00, 0x7AC00);
    let p = fixture(h, owner, member).await;
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };

    // One selection writes one event of that kind and nothing else.
    let mut bodies = Vec::new();
    for (index, (kind, label, purpose)) in KINDS.into_iter().enumerate() {
        let read = commands.read(member, TOPIC).await.unwrap();
        assert_eq!(read.generated_version, index as u64);
        let request = commands.request_of(TEMPLATES_COMMAND + index as u128, &read, kind);
        let before = replay(&p, TEMPLATES_LABEL).await;
        let receipt = commands
            .generate(None, member, request.clone())
            .await
            .unwrap_or_else(|error| panic!("{TEMPLATES_LABEL}: {kind}: {error:?}"));
        assert_eq!(receipt.version, 1, "{kind} is its own number 1");
        let candidate = observed.last();
        assert_eq!(candidate.events.len(), 1);
        assert_eq!(candidate.content_writes.len(), 1);
        let recorded = &candidate.events[0];
        assert_eq!(recorded.header.stream_id, generated);
        assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
        let draft = draft_of(recorded);
        assert_eq!(
            (draft.kind, draft.version),
            (crate::GENERATED_ARTIFACT_KINDS[index], 1)
        );
        assert_eq!(
            candidate.idempotency.request_digest,
            {
                let mut hasher = Sha256::new();
                lp(&mut hasher, "artifact-generate-v1");
                hasher.update(TOPIC.as_bytes());
                lp(&mut hasher, kind);
                hasher.update(4_u64.to_be_bytes());
                hasher.update(1_u64.to_be_bytes());
                hasher.update((index as u64).to_be_bytes());
                let digest: [u8; 32] = hasher.finalize().into();
                digest
            },
            "{kind}: the kind is part of the digest"
        );
        let declared: BTreeMap<Uuid, u64> = candidate
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect();
        assert_eq!(
            declared.get(&generated),
            Some(&(index as u64)),
            "the expected version is the stream's event count, whatever the kind"
        );
        let after = replay(&p, TEMPLATES_LABEL).await;
        assert_eq!(after.events.len(), before.events.len() + 1);
        let body = p
            .content
            .get(&draft.body)
            .await
            .unwrap()
            .expect("the stored body");
        assert!(body.starts_with(&format!("# {label} draft\n\n")), "{kind}");
        assert!(
            body.contains(&format!("- {purpose}: Unconfirmed\n")),
            "{kind}"
        );
        assert!(body.contains(&format!("> {WORDING}")));
        assert!(!contains_uuid(&body));
        bodies.push(body);
    }
    assert_eq!(
        bodies
            .iter()
            .map(|body| body.lines().next().unwrap())
            .collect::<Vec<_>>(),
        [
            "# PRD draft",
            "# UX draft",
            "# Architecture draft",
            "# Epic draft",
            "# Story draft"
        ]
    );
    for body in &bodies[1..] {
        assert_eq!(sections_of(body)[..4], sections_of(&bodies[0])[..4]);
    }

    // Both members read the same five drafts, none superseding another.
    let owner_read = commands.read(owner, TOPIC).await.unwrap();
    let member_read = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(owner_read, member_read);
    assert_eq!(owner_read.generated_version, 5);
    assert_eq!(
        owner_read
            .drafts
            .iter()
            .map(|draft| (
                draft.kind.as_str(),
                draft.version,
                draft.superseded,
                draft.standing
            ))
            .collect::<Vec<_>>(),
        [
            ("Story", 1, false, DraftStandingWire::Current),
            ("Epic", 1, false, DraftStandingWire::Current),
            ("Architecture", 1, false, DraftStandingWire::Current),
            ("UX", 1, false, DraftStandingWire::Current),
            ("PRD", 1, false, DraftStandingWire::Current),
        ]
    );
    let json = serde_json::to_string(&owner_read).unwrap();
    assert!(!contains_uuid(&json));
    transcript.push_str(&format!("{TEMPLATES_LABEL}: five kinds {json}\n"));

    // A replay belongs to its kind: the same command id for another kind is a
    // different digest. Another kind's write moves the stream, so a stale
    // view conflicts whatever the kind of the writer.
    // The request the member sent when the stream held one event.
    let mut ux_request = commands.request_of(TEMPLATES_COMMAND + 1, &owner_read, "ux");
    ux_request.generated_version = 1;
    let batches = observed.count();
    assert_eq!(
        commands
            .generate(None, member, ux_request.clone())
            .await
            .unwrap()
            .version,
        1
    );
    assert_eq!(observed.count(), batches, "a replay commits nothing");
    let mut other_kind = ux_request;
    other_kind.kind = "story".into();
    assert_eq!(
        commands.generate(None, member, other_kind).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(observed.count(), batches);
    let stale = commands.request_of(TEMPLATES_COMMAND + 20, &owner_read, "epic");
    assert_eq!(
        commands
            .generate(
                None,
                owner,
                commands.request_of(TEMPLATES_COMMAND + 21, &owner_read, "story")
            )
            .await
            .unwrap()
            .version,
        2,
        "a second Story is Story's own number 2"
    );
    let ledger = replay(&p, TEMPLATES_LABEL).await;
    assert_eq!(
        commands.generate(None, member, stale).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(replay(&p, TEMPLATES_LABEL).await.events, ledger.events);

    // A public objection reaches the open points of every kind's newest
    // draft. Updating one kind renders only that kind's part and leaves the
    // others; marking is per kind, so the same number of two kinds is two
    // drafts.
    compete(&p, owner, member, Competing::NewObjection).await;
    let read = commands.read(member, TOPIC).await.unwrap();
    for draft in read.drafts.iter().filter(|draft| !draft.superseded) {
        assert_eq!(
            draft.standing,
            DraftStandingWire::ReviewNeeded,
            "{}",
            draft.kind
        );
        assert_eq!(
            draft.pending.as_ref().map(|pending| pending
                .parts
                .iter()
                .map(|part| part.heading.as_str())
                .collect::<Vec<_>>()),
            Some(vec!["Open dissent and unresolved points"]),
            "{}",
            draft.kind
        );
    }
    let ux_before = bodies[1].clone();
    let update = commands.update_request_for(TEMPLATES_COMMAND + 30, &read, "ux", "UX");
    let ux2 = commands
        .update(None, member, update.clone())
        .await
        .expect("ux update");
    assert_eq!(ux2.version, 2);
    let candidate = observed.last();
    let regenerated = regenerated_of(&candidate.events[0]);
    assert_eq!(
        (
            regenerated.kind,
            regenerated.version,
            regenerated.base_version
        ),
        (crate::GeneratedArtifactKind::Ux, 2, 1)
    );
    assert_eq!(candidate.idempotency.key.command_type, "UpdateArtifact");
    assert_eq!(
        candidate.idempotency.request_digest,
        kind_command_digest(
            "artifact-update-v1",
            [
                1,
                read.topic_version,
                read.official_stream_version,
                read.generated_version
            ],
            "ux"
        )
    );
    let ux_after = p.content.get(&regenerated.body).await.unwrap().unwrap();
    assert!(ux_after.starts_with("# UX draft\n\n"));
    assert_eq!(sections_of(&ux_after)[..3], sections_of(&ux_before)[..3]);
    assert_eq!(sections_of(&ux_after)[4], sections_of(&ux_before)[4]);
    assert_ne!(sections_of(&ux_after)[3], sections_of(&ux_before)[3]);
    let read = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(
        read.drafts
            .iter()
            .filter(|draft| !draft.superseded)
            .map(|draft| (draft.kind.as_str(), draft.version, draft.standing))
            .collect::<Vec<_>>(),
        [
            ("UX", 2, DraftStandingWire::Current),
            ("Story", 2, DraftStandingWire::ReviewNeeded),
            ("Epic", 1, DraftStandingWire::ReviewNeeded),
            ("Architecture", 1, DraftStandingWire::ReviewNeeded),
            ("PRD", 1, DraftStandingWire::ReviewNeeded),
        ]
    );
    let mark_ux = commands.mark_request_for(TEMPLATES_COMMAND + 31, &read, "ux", "UX");
    assert_eq!(
        commands.mark(None, member, mark_ux).await.unwrap().version,
        2
    );
    assert_eq!(
        observed.last().idempotency.request_digest,
        kind_command_digest(
            "artifact-mark-v1",
            [
                2,
                read.topic_version,
                read.official_stream_version,
                read.generated_version
            ],
            "ux"
        )
    );
    // PRD v1 is updated to its own v2 and marked: the number 2 is free for PRD.
    let read = commands.read(member, TOPIC).await.unwrap();
    let prd_update = commands.update_request_for(TEMPLATES_COMMAND + 32, &read, "prd", "PRD");
    assert_eq!(
        commands
            .update(None, member, prd_update)
            .await
            .unwrap()
            .version,
        2
    );
    let read = commands.read(member, TOPIC).await.unwrap();
    let mark_prd = commands.mark_request_for(TEMPLATES_COMMAND + 33, &read, "prd", "PRD");
    assert_eq!(
        commands.mark(None, member, mark_prd).await.unwrap().version,
        2
    );
    let read = commands.read(owner, TOPIC).await.unwrap();
    let marked: Vec<_> = read
        .drafts
        .iter()
        .filter(|draft| draft.status == ArtifactStatusWire::OfficialMarked)
        .map(|draft| (draft.kind.as_str(), draft.version))
        .collect();
    assert_eq!(marked, [("PRD", 2), ("UX", 2)]);
    // Each kind's version is marked once; another kind's mark is not it.
    let again = commands.mark_request_for(TEMPLATES_COMMAND + 34, &read, "ux", "UX");
    assert!(matches!(
        commands.mark(None, member, again).await,
        Err(WorkbenchError::Invalid(_))
    ));
    let epic_pending = commands.mark_request_for(TEMPLATES_COMMAND + 35, &read, "epic", "Epic");
    assert!(matches!(
        commands.mark(None, member, epic_pending).await,
        Err(WorkbenchError::Invalid(_))
    ));
    let mut state = crate::GeneratedArtifactState::default();
    for recorded in p.reader.load_events(generated).await.unwrap() {
        let DomainEvent::GeneratedArtifact(event) = &recorded.event else {
            panic!("{TEMPLATES_LABEL}: not a generated event")
        };
        ideapot_domain::artifact::generated::evolve(&mut state, recorded.header.event_id, event)
            .expect("the stream folds");
    }
    assert_eq!(state.drafts.len(), 8);
    assert!(state.mark_of(crate::GeneratedArtifactKind::Ux, 2).is_some());
    assert!(state
        .mark_of(crate::GeneratedArtifactKind::Prd, 2)
        .is_some());
    assert!(state
        .mark_of(crate::GeneratedArtifactKind::Story, 2)
        .is_none());
    assert!(state
        .mark_of(crate::GeneratedArtifactKind::Epic, 1)
        .is_none());
    transcript.push_str(&format!(
        "{TEMPLATES_LABEL}: updates and marks per kind drafts {} marks {}\n",
        state.drafts.len(),
        state.marks.len()
    ));

    // A withdrawn input makes every kind's drafts unavailable with no body,
    // and an update or a mark of any kind is refused with no write.
    compete(&p, owner, member, Competing::MaterialWithdrawal).await;
    for viewer in [owner, member] {
        let read = commands.read(viewer, TOPIC).await.unwrap();
        assert_eq!(read.drafts.len(), 8);
        for draft in &read.drafts {
            assert_eq!(
                draft.standing,
                DraftStandingWire::SourceUnavailable,
                "{} v{}",
                draft.kind,
                draft.version
            );
            assert!(draft.body.is_none() && draft.sections.is_empty() && draft.update.is_none());
        }
        let json = serde_json::to_string(&read).unwrap();
        assert!(!contains_uuid(&json) && !json.contains(MATERIAL_TITLE));
    }
    let ledger = replay(&p, TEMPLATES_LABEL).await;
    let read = commands.read(member, TOPIC).await.unwrap();
    for (index, (kind, label, _)) in KINDS.into_iter().enumerate() {
        let update =
            commands.update_request_for(TEMPLATES_COMMAND + 40 + index as u128, &read, kind, label);
        assert!(
            matches!(
                commands.update(None, member, update).await,
                Err(WorkbenchError::Invalid(_))
            ),
            "{kind}"
        );
        let mark =
            commands.mark_request_for(TEMPLATES_COMMAND + 50 + index as u128, &read, kind, label);
        assert!(
            matches!(
                commands.mark(None, member, mark).await,
                Err(WorkbenchError::Invalid(_))
            ),
            "{kind}"
        );
    }
    assert_eq!(replay(&p, TEMPLATES_LABEL).await.events, ledger.events);

    // A removed member's replay of any kind and read are not found.
    compete(&p, owner, member, Competing::MemberRemoval).await;
    let replayed = commands.request_of(TEMPLATES_COMMAND + 2, &owner_read, "architecture");
    assert_eq!(
        commands.generate(None, member, replayed).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        commands.read(member, TOPIC).await,
        Err(WorkbenchError::NotFound)
    );
    transcript.push_str(&format!("{TEMPLATES_LABEL}: withdrawn removed ok\n"));
}
