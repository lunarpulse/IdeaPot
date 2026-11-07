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
    generate_artifact, generated_artifact_stream_id, ArtifactPorts, ArtifactService,
    GenerateArtifactReceipt, GenerateArtifactRequest, GeneratedArtifactEvent, TopicSnapshotGuard,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::artifact::{ArtifactsWire, DraftStandingWire};

const TOPIC: Uuid = Uuid::from_u128(0x7A000);
const OTHER_TOPIC: Uuid = Uuid::from_u128(0x7A001);
const OWNER_AGREE: Uuid = Uuid::from_u128(0x7A010);
const MEMBER_AGREE: Uuid = Uuid::from_u128(0x7A011);
const MATERIAL: Uuid = Uuid::from_u128(0x7A012);
const PREMISE_P: Uuid = Uuid::from_u128(0x7A013);
const PREMISE_Q: Uuid = Uuid::from_u128(0x7A014);
const OBJECTION: Uuid = Uuid::from_u128(0x7A015);
const OWNER_HANDLE: &str = "artifact_owner";
const MEMBER_HANDLE: &str = "artifact_member";
const WORDING: &str = "Adopt the written-decision pilot";
const CONDITIONS: &str = "Only reversible steps";
const UNCERTAINTY: &str = "Demand is unknown";
const MATERIAL_TITLE: &str = "Pilot log";
const P_TEXT: &str = "Most decisions are written down";
const P_CONDITION: &str = "Confirm with the decision log audit";
const Q_TEXT: &str = "Teams keep meeting notes";
const NOW_MILLIS: i64 = 1_762_300_000_000;
const NOW_MICROS: i64 = NOW_MILLIS * 1_000;
const COMMAND: u128 = 0x7A731;
const LABEL: &str = "artifact_generated";

fn human(id: Uuid) -> crate::Principal {
    crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

fn reference(counter: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(0x7A020 + counter),
        version: 1,
    }
}

fn write(counter: u128, body: &str) -> ContentWrite {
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
enum Competing {
    NewObjection,
    Reofficialization,
    MemberRemoval,
    MaterialWithdrawal,
}

async fn compete(p: &PersistencePorts, owner: Uuid, member: Uuid, competing: Competing) {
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
                reason: reference(20),
            }),
            Some("Wrong file"),
        ),
    };
    candidate.content_writes = write_reason
        .map(|reason| vec![write(20, reason)])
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
async fn fixture(h: &impl PersistenceHarness, owner: Uuid, member: Uuid) -> PersistencePorts {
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
    bad.kind = "ux".into();
    assert_eq!(
        commands.generate(None, member, bad).await,
        Err(WorkbenchError::Invalid(
            "Only a PRD draft can be generated.".into()
        ))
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
