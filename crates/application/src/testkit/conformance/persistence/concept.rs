// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 7 entry 5: concepts and independent meanings. Every concept fact of
//! a topic is an event on the topic's one concept stream (attributed to the
//! topic workbench), written in one batch with its bodies and the receipt; a
//! command without sources declares the topic and concept streams only, one
//! that chooses sources also declares the cited streams and holds the
//! topic-wide guard. Two members create, add and correct meanings; replays,
//! a different digest, a removed member, stale versions, bad sources and
//! anything committed after the judged snapshot, every commit fault and a
//! withdrawn private source behave the same on every backend, and a private
//! source reads for its owner only.
use super::client_relay_support::lp;
use super::officialization::officialization_events;
use super::*;
use crate::services::workbench::WorkbenchError;
use crate::testkit::{
    determinism_fakes::FakeClock, determinism_fakes::FakeId, inspection::contains_uuid,
};
use crate::{
    add_meaning, client_relay_stream_id, concept_stream_id, correct_meaning, create_concept,
    record_client_opinion, AddMeaningRequest, ClientChannel, ConceptCreated, ConceptEvent,
    ConceptReceipt, ConceptService, ConceptSource, CorrectMeaningRequest, CreateConceptRequest,
    MeaningAdded, MeaningCorrected, RecordClientOpinionRequest, TopicCommandPorts,
    TopicSnapshotGuardScope,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{
    ConceptMaterialCandidateWire, ConceptSourceChoiceWire, ConceptSourceKindWire,
    ConceptSourceWire, ConceptStatementCandidateWire, ConceptWire, ConceptsWire,
    MeaningVersionWire, MeaningWire,
};

mod correction;
pub(super) use correction::concept_correction;

const TOPIC: Uuid = Uuid::from_u128(0x8A000);
const OTHER_TOPIC: Uuid = Uuid::from_u128(0x8A001);
const PUBLIC: Uuid = Uuid::from_u128(0x8A010);
const PRIVATE: Uuid = Uuid::from_u128(0x8A011);
const LATE: Uuid = Uuid::from_u128(0x8A012);
const OUTSIDER: Uuid = Uuid::from_u128(0x8A0FF);
const OWNER_HANDLE: &str = "concept_owner";
const MEMBER_HANDLE: &str = "concept_member";
const PUBLIC_TITLE: &str = "Pilot log";
const PRIVATE_TITLE: &str = "Owner private notes";
const NOW_MILLIS: i64 = 1_762_300_000_000;
const NOW_MICROS: i64 = NOW_MILLIS * 1_000;
const SAID_ON: i64 = 1_762_128_000_000_000;
const SOURCE_UNAVAILABLE: MessageCodeWire = MessageCodeWire::SourceUnavailable;
const NO_TARGET: MessageCodeWire = MessageCodeWire::ConceptNotInTopic;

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
        content_id: Uuid::from_u128(0x8A020 + counter),
        version: 1,
    }
}

fn issued(counter: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(counter),
        version: 1,
    }
}

fn declarations(candidate: &CommitBatch) -> BTreeMap<Uuid, u64> {
    candidate
        .expected_versions
        .iter()
        .map(|expected| (expected.stream_id, expected.version))
        .collect()
}

fn written(candidate: &CommitBatch) -> Vec<(ContentRef, String)> {
    candidate
        .content_writes
        .iter()
        .map(|write| (write.reference.clone(), write.body.clone()))
        .collect()
}

fn concept_event(recorded: &RecordedDomainEvent) -> &ConceptEvent {
    match &recorded.event {
        DomainEvent::Concept(event) => event,
        other => panic!("concept: not a concept event: {other:?}"),
    }
}

fn numbers(receipt: &ConceptReceipt) -> (u64, u64, u64) {
    (receipt.concept, receipt.meaning, receipt.version)
}

fn statement(handle: u64, version: u64) -> ConceptSourceChoiceWire {
    ConceptSourceChoiceWire {
        kind: ConceptSourceKindWire::Statement,
        handle,
        version,
    }
}

fn material(handle: u64, version: u64) -> ConceptSourceChoiceWire {
    ConceptSourceChoiceWire {
        kind: ConceptSourceKindWire::Material,
        handle,
        version,
    }
}

/// The one event of a concept command: on the concept stream, caused and
/// correlated by the command key, the principal as actor, its canonical
/// payload, attributed to the topic.
fn assert_header(candidate: &CommitBatch, who: Uuid, command: u128) {
    assert_eq!(candidate.events.len(), 1);
    let recorded = &candidate.events[0];
    assert_eq!(recorded.header.stream_id, concept_stream_id(TOPIC));
    assert_eq!(recorded.header.causation_id, fixture_uuid(command));
    assert_eq!(recorded.header.correlation_id, fixture_uuid(command));
    assert_eq!(recorded.header.actor, human(who).actor);
    assert_eq!(recorded.header.recorded_at, NOW_MICROS);
    assert_eq!(recorded.header.schema_version, 1);
    assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
}

fn key(who: Uuid, command_type: &str, command: u128) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: who,
        command_type: command_type.into(),
        scope_marker: TOPIC.to_string(),
        key: fixture_uuid(command),
    }
}

/// Independent oracle of the digest bytes: the tag, then each logical input
/// in order; the candidate snapshot only when sources are chosen.
fn sources_digest(hasher: &mut Sha256, snapshot: u64, sources: &[ConceptSourceChoiceWire]) {
    hasher.update((sources.len() as u64).to_be_bytes());
    if sources.is_empty() {
        return;
    }
    hasher.update(snapshot.to_be_bytes());
    for source in sources {
        hasher.update([match source.kind {
            ConceptSourceKindWire::Statement => 1u8,
            ConceptSourceKindWire::Material => 2u8,
        }]);
        hasher.update(source.handle.to_be_bytes());
        hasher.update(source.version.to_be_bytes());
    }
}

fn create_digest(
    term: &str,
    text: &str,
    snapshot: u64,
    sources: &[ConceptSourceChoiceWire],
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-create-v1");
    hasher.update(TOPIC.as_bytes());
    lp(&mut hasher, term);
    lp(&mut hasher, text);
    sources_digest(&mut hasher, snapshot, sources);
    hasher.finalize().into()
}

fn add_digest(
    concept: u64,
    text: &str,
    snapshot: u64,
    sources: &[ConceptSourceChoiceWire],
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-add-meaning-v1");
    hasher.update(TOPIC.as_bytes());
    hasher.update(concept.to_be_bytes());
    lp(&mut hasher, text);
    sources_digest(&mut hasher, snapshot, sources);
    hasher.finalize().into()
}

fn correct_digest(
    (concept, meaning, version): (u64, u64, u64),
    text: &str,
    reason: &str,
    snapshot: u64,
    sources: &[ConceptSourceChoiceWire],
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-correct-meaning-v1");
    hasher.update(TOPIC.as_bytes());
    hasher.update(concept.to_be_bytes());
    hasher.update(meaning.to_be_bytes());
    hasher.update(version.to_be_bytes());
    lp(&mut hasher, text);
    lp(&mut hasher, reason);
    sources_digest(&mut hasher, snapshot, sources);
    hasher.finalize().into()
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

/// What a concept command is sent with.
#[derive(Clone)]
struct Choice {
    snapshot: u64,
    sources: Vec<ConceptSourceChoiceWire>,
}

impl Choice {
    fn none() -> Self {
        Self {
            snapshot: 0,
            sources: Vec::new(),
        }
    }
}

/// The real concept commands and the S-06 read, over the named workbench.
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

    async fn create(
        &self,
        pinned: Option<WorkbenchSnapshot>,
        who: Uuid,
        command: u128,
        (term, text): (&str, &str),
        choice: &Choice,
    ) -> Result<ConceptReceipt, WorkbenchError> {
        self.create_in(pinned, who, TOPIC, command, (term, text), choice)
            .await
    }

    async fn create_in(
        &self,
        pinned: Option<WorkbenchSnapshot>,
        who: Uuid,
        topic: Uuid,
        command: u128,
        (term, text): (&str, &str),
        choice: &Choice,
    ) -> Result<ConceptReceipt, WorkbenchError> {
        let reads = self.named(pinned);
        create_concept(
            &TopicCommandPorts {
                commit: self.commit,
                reads: &reads,
                ids: self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            CreateConceptRequest {
                topic_id: topic,
                command_id: fixture_uuid(command),
                term: term.into(),
                text: text.into(),
                candidate_snapshot: choice.snapshot,
                sources: choice.sources.clone(),
            },
        )
        .await
    }

    async fn add(
        &self,
        pinned: Option<WorkbenchSnapshot>,
        who: Uuid,
        command: u128,
        (concept, text): (u64, &str),
        choice: &Choice,
    ) -> Result<ConceptReceipt, WorkbenchError> {
        let reads = self.named(pinned);
        add_meaning(
            &TopicCommandPorts {
                commit: self.commit,
                reads: &reads,
                ids: self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            AddMeaningRequest {
                topic_id: TOPIC,
                command_id: fixture_uuid(command),
                concept,
                text: text.into(),
                candidate_snapshot: choice.snapshot,
                sources: choice.sources.clone(),
            },
        )
        .await
    }

    async fn correct(
        &self,
        pinned: Option<WorkbenchSnapshot>,
        who: Uuid,
        command: u128,
        target: (u64, u64, u64),
        (text, reason): (&str, &str),
        choice: &Choice,
    ) -> Result<ConceptReceipt, WorkbenchError> {
        let reads = self.named(pinned);
        correct_meaning(
            &TopicCommandPorts {
                commit: self.commit,
                reads: &reads,
                ids: self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            CorrectMeaningRequest {
                topic_id: TOPIC,
                command_id: fixture_uuid(command),
                concept: target.0,
                meaning: target.1,
                version: target.2,
                text: text.into(),
                reason: reason.into(),
                candidate_snapshot: choice.snapshot,
                sources: choice.sources.clone(),
            },
        )
        .await
    }

    async fn statement(&self, who: Uuid, command: u128) -> u64 {
        let reads = self.named(None);
        record_client_opinion(
            &TopicCommandPorts {
                commit: self.commit,
                reads: &reads,
                ids: self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            RecordClientOpinionRequest {
                topic_id: TOPIC,
                command_id: fixture_uuid(command),
                quote: "Accounts are billing entities".into(),
                speaker: "Ms. Han".into(),
                channel: ClientChannel::Email,
                source_time_micros: SAID_ON,
                changes: Vec::new(),
            },
        )
        .await
        .expect("concept: client statement")
        .statement
    }

    fn service(&self) -> ConceptService {
        ConceptService::new(
            Arc::new(self.named(None)),
            self.p.access.clone(),
            self.p.content.clone(),
            self.clock.clone(),
        )
    }

    async fn read(&self, viewer: Uuid, topic: Uuid) -> Result<ConceptsWire, WorkbenchError> {
        self.service()
            .read_reflected(viewer, topic)
            .await
            .map(|(mut read, _)| {
                read.read_at_micros = 0;
                read
            })
    }

    async fn head(&self) -> LedgerPosition {
        self.p
            .workbench
            .workbench_snapshot(TOPIC)
            .await
            .unwrap()
            .unwrap()
            .access
            .authorization_position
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

/// Raw fixture at topic version 2: the owner opens the topic and admits the
/// member; the owner registers a topic-members material "Pilot log" and an
/// Only-me material "Owner private notes".
async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
    let mut seed = batch(
        owner,
        0x8A050,
        &[(TOPIC, 0, 2), (PUBLIC, 0, 1), (PRIVATE, 0, 1)],
    );
    seed.content_writes = [
        "Concept pilot",
        "Agree what the words mean",
        PUBLIC_TITLE,
        "Day one notes",
        PRIVATE_TITLE,
        "Private body",
    ]
    .into_iter()
    .enumerate()
    .map(|(counter, body)| ContentWrite {
        reference: reference(counter as u128),
        body: body.into(),
    })
    .collect();
    let registered = |material_id, title: u128, body: u128, audience| {
        DomainEvent::MaterialRegistered(crate::MaterialRegistered {
            schema_version: 1,
            material_id,
            topic_id: TOPIC,
            title: reference(title),
            body: reference(body),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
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
            registered(PUBLIC, 2, 3, crate::MaterialAudience::TopicMembers),
            registered(PRIVATE, 4, 5, crate::MaterialAudience::Registrant),
        ],
    );
    for recorded in &mut seed.events {
        recorded.header.recorded_at = NOW_MICROS - 1_000_000;
    }
    p.commit.commit(seed).await.expect("concept: seed");
}

/// A second topic the owner alone holds, to prove isolation.
async fn seed_other(p: &PersistencePorts, owner: Uuid) {
    let mut other = batch(owner, 0x8A060, &[(OTHER_TOPIC, 0, 1)]);
    other.content_writes = ["Other topic", "Other purpose"]
        .into_iter()
        .enumerate()
        .map(|(counter, body)| ContentWrite {
            reference: reference(0x40 + counter as u128),
            body: body.into(),
        })
        .collect();
    officialization_events(
        &mut other,
        vec![DomainEvent::TopicOpened(crate::decide_open_topic(
            crate::OpenTopic {
                topic_id: OTHER_TOPIC,
                owner_id: owner,
                title: reference(0x40),
                purpose: reference(0x41),
            },
        ))],
    );
    other.events[0].header.recorded_at = NOW_MICROS - 1_000_000;
    p.commit.commit(other).await.expect("concept: other topic");
}

/// A competing registration of a topic-members material after a judged
/// snapshot: topic-attributed, on a stream nothing declares.
async fn compete_with_material(p: &PersistencePorts, owner: Uuid, identity: u128) {
    let mut late = batch(owner, identity, &[(LATE, 0, 1)]);
    late.content_writes = vec![
        ContentWrite {
            reference: reference(0x50),
            body: "Late notes".into(),
        },
        ContentWrite {
            reference: reference(0x51),
            body: "Late body".into(),
        },
    ];
    officialization_events(
        &mut late,
        vec![DomainEvent::MaterialRegistered(crate::MaterialRegistered {
            schema_version: 1,
            material_id: LATE,
            topic_id: TOPIC,
            title: reference(0x50),
            body: reference(0x51),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: crate::MaterialAudience::TopicMembers,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        })],
    );
    p.commit
        .commit(late)
        .await
        .expect("concept: competing material");
}

/// A fault at `stage` leaves nothing of `candidate`: every declared stream
/// stays at its declared version, with no content or receipt; the same batch
/// then commits once and its retry returns the same receipt.
async fn rolled_back(
    h: &impl PersistenceHarness,
    p: &PersistencePorts,
    candidate: &CommitBatch,
    stage: CommitStage,
) {
    let before = replay(p, "concept: rollback").await;
    h.fail_next_commit_at(stage).await;
    assert!(
        matches!(
            p.commit.commit(candidate.clone()).await,
            Err(PortError::Unavailable(_))
        ),
        "concept fault_{stage:?}"
    );
    assert_eq!(
        replay(p, "concept: rollback").await.events,
        before.events,
        "concept fault_{stage:?}: ledger rolls back"
    );
    for expected in &candidate.expected_versions {
        assert_eq!(
            p.reader
                .load_events(expected.stream_id)
                .await
                .unwrap()
                .len() as u64,
            expected.version,
            "concept fault_{stage:?}: no partial stream"
        );
    }
    for write in &candidate.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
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
        "concept fault_{stage:?}: no receipt"
    );
    let receipt = p
        .commit
        .commit(candidate.clone())
        .await
        .expect("concept: recover");
    assert_eq!(
        p.commit
            .commit(candidate.clone())
            .await
            .expect("concept: retry"),
        receipt
    );
}

fn source_wire(
    kind: ConceptSourceKindWire,
    handle: u64,
    title: Option<&str>,
    version: u64,
    current_version: u64,
) -> ConceptSourceWire {
    ConceptSourceWire {
        kind,
        handle,
        title: title.map(Into::into),
        version,
        current_version,
        connector: false,
    }
}

pub(super) async fn concept(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let stream = concept_stream_id(TOPIC);
    let relay = client_relay_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));

    // Topic version 2; nothing on the concept stream yet.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    seed_other(&p, owner).await;
    let seeded = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(seeded.access.facts.version, 2);
    let topic_events = p.reader.load_events(TOPIC).await.unwrap();
    assert_eq!(topic_events.len(), 2);
    assert!(p.reader.load_events(stream).await.unwrap().is_empty());
    let ids = FakeId::new(0x8A100, 0x8A100);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };

    // Every viewer's candidates are theirs: the owner may cite both
    // materials, the member only the topic-members one. The sets differ, so
    // do their snapshot names, and neither tells of the other's.
    let owner_read = commands.read(owner, TOPIC).await.unwrap();
    let member_read = commands.read(member, TOPIC).await.unwrap();
    assert!(owner_read.concepts.is_empty() && member_read.concepts.is_empty());
    let titles = |read: &ConceptsWire| -> Vec<String> {
        read.material_candidates
            .iter()
            .map(|candidate| candidate.title.clone())
            .collect()
    };
    let mut owner_titles = titles(&owner_read);
    owner_titles.sort();
    assert_eq!(
        owner_titles,
        [PRIVATE_TITLE.to_owned(), PUBLIC_TITLE.to_owned()]
    );
    assert_eq!(titles(&member_read), [PUBLIC_TITLE.to_owned()]);
    assert_ne!(
        owner_read.candidate_snapshot,
        member_read.candidate_snapshot
    );
    assert_eq!(
        (
            owner_read.statement_candidates.len(),
            member_read.statement_candidates.len()
        ),
        (0, 0)
    );

    // The member records a client statement the team may cite: statement 1.
    assert_eq!(commands.statement(member, 0x8A030).await, 1);
    let owner_read = commands.read(owner, TOPIC).await.unwrap();
    assert_eq!(
        owner_read.statement_candidates,
        [ConceptStatementCandidateWire {
            statement: 1,
            version: 1
        }]
    );
    let handle_of = |read: &ConceptsWire, title: &str| {
        read.material_candidates
            .iter()
            .find(|candidate| candidate.title == title)
            .expect("concept: a candidate")
            .handle
    };
    let public_handle = handle_of(&owner_read, PUBLIC_TITLE);
    let private_handle = handle_of(&owner_read, PRIVATE_TITLE);
    let relay_version = p.reader.load_events(relay).await.unwrap().len() as u64;
    assert_eq!(relay_version, 1);

    // The owner creates concept 1 with its first meaning and three sources:
    // the statement, the public material and the owner's private material.
    let sources = vec![
        statement(1, 1),
        material(public_handle, 1),
        material(private_handle, 1),
    ];
    let choice = Choice {
        snapshot: owner_read.candidate_snapshot,
        sources: sources.clone(),
    };
    let head = commands.head().await;
    let created = commands
        .create(
            None,
            owner,
            0x8A031,
            ("  Account ", "A billing entity\nof a customer "),
            &choice,
        )
        .await
        .expect("concept: create");
    assert_eq!(numbers(&created), (1, 1, 1));
    assert!(!created.cursor.is_empty());
    let created_batch = observed.last();
    assert_eq!(
        declarations(&created_batch),
        [
            (TOPIC, 2),
            (stream, 0),
            (relay, relay_version),
            (PUBLIC, 1),
            (PRIVATE, 1)
        ]
        .into(),
        "concept: the cited streams are declared at their judged versions"
    );
    let guard = created_batch
        .topic_guard
        .as_ref()
        .expect("concept: a source-choosing command holds the topic guard");
    assert_eq!(guard.topic_id, TOPIC);
    assert_eq!(guard.snapshot_position, head);
    assert!(matches!(guard.scope, TopicSnapshotGuardScope::All));
    assert_eq!(
        written(&created_batch),
        [
            (issued(0x8A103), "Account".to_owned()),
            (
                issued(0x8A104),
                "A billing entity\nof a customer".to_owned()
            ),
        ]
    );
    assert_eq!(
        created_batch.idempotency.key,
        key(owner, "CreateConcept", 0x8A031)
    );
    assert_eq!(
        created_batch.idempotency.request_digest,
        create_digest(
            "Account",
            "A billing entity\nof a customer",
            owner_read.candidate_snapshot,
            &sources
        )
    );
    let first_created = ConceptCreated {
        topic_id: TOPIC,
        topic_version: 2,
        concept: 1,
        meaning: 1,
        version: 1,
        term: issued(0x8A103),
        text: issued(0x8A104),
        author: owner,
        sources: vec![
            ConceptSource::ClientStatement {
                statement: 1,
                version: 1,
            },
            ConceptSource::Material {
                material_id: PUBLIC,
                version: 1,
            },
            ConceptSource::Material {
                material_id: PRIVATE,
                version: 1,
            },
        ],
    };
    assert_eq!(
        concept_event(&created_batch.events[0]),
        &ConceptEvent::ConceptCreated(first_created.clone())
    );
    assert_eq!(concept_event(&created_batch.events[0]).topic_id(), TOPIC);
    assert_header(&created_batch, owner, 0x8A031);
    assert_eq!(
        p.reader.load_events(stream).await.unwrap(),
        created_batch.events
    );

    // The member adds an independent meaning of the same concept; no source,
    // so the batch declares the topic and concept streams and no guard.
    let added = commands
        .add(
            None,
            member,
            0x8A032,
            (1, "A login identity"),
            &Choice::none(),
        )
        .await
        .expect("concept: add");
    assert_eq!(numbers(&added), (1, 2, 1));
    let added_batch = observed.last();
    assert!(added_batch.topic_guard.is_none());
    assert_eq!(declarations(&added_batch), [(TOPIC, 2), (stream, 1)].into());
    assert_eq!(
        written(&added_batch),
        [(issued(0x8A105), "A login identity".to_owned())]
    );
    assert_eq!(
        added_batch.idempotency.key,
        key(member, "AddMeaning", 0x8A032)
    );
    assert_eq!(
        added_batch.idempotency.request_digest,
        add_digest(1, "A login identity", 0, &[])
    );
    assert_eq!(
        concept_event(&added_batch.events[0]),
        &ConceptEvent::MeaningAdded(MeaningAdded {
            topic_id: TOPIC,
            topic_version: 2,
            concept: 1,
            meaning: 2,
            version: 1,
            text: issued(0x8A105),
            author: member,
            sources: Vec::new(),
        })
    );
    assert_header(&added_batch, member, 0x8A032);

    // The member corrects the owner's meaning 1 version 1 with a reason and
    // an empty source list (the owner's private source is not copied).
    let corrected = commands
        .correct(
            None,
            member,
            0x8A033,
            (1, 1, 1),
            ("A paying customer organisation", "Billing is per customer"),
            &Choice::none(),
        )
        .await
        .expect("concept: correct");
    assert_eq!(numbers(&corrected), (1, 1, 2));
    let corrected_batch = observed.last();
    assert!(corrected_batch.topic_guard.is_none());
    assert_eq!(
        declarations(&corrected_batch),
        [(TOPIC, 2), (stream, 2)].into()
    );
    assert_eq!(
        written(&corrected_batch),
        [
            (issued(0x8A106), "A paying customer organisation".to_owned()),
            (issued(0x8A107), "Billing is per customer".to_owned()),
        ]
    );
    assert_eq!(
        corrected_batch.idempotency.request_digest,
        correct_digest(
            (1, 1, 1),
            "A paying customer organisation",
            "Billing is per customer",
            0,
            &[]
        )
    );
    assert_eq!(
        concept_event(&corrected_batch.events[0]),
        &ConceptEvent::MeaningCorrected(MeaningCorrected {
            topic_id: TOPIC,
            topic_version: 2,
            concept: 1,
            meaning: 1,
            previous_version: 1,
            version: 2,
            text: issued(0x8A106),
            reason: issued(0x8A107),
            author: member,
            sources: Vec::new(),
        })
    );
    assert_header(&corrected_batch, member, 0x8A033);
    let concept_events = p.reader.load_events(stream).await.unwrap();
    assert_eq!(
        concept_events,
        [
            created_batch.events.clone(),
            added_batch.events.clone(),
            corrected_batch.events.clone(),
        ]
        .concat()
    );
    for (reference, body) in [
        (&first_created.term, "Account"),
        (&first_created.text, "A billing entity\nof a customer"),
    ] {
        assert_eq!(
            p.content.get(reference).await.unwrap().as_deref(),
            Some(body)
        );
    }

    // Replays, a mismatched retry, a missing target, a stale version, bad
    // sources and a non-member are all refused or served without a commit.
    let batches = observed.count();
    let ledger = replay(&p, "concept: replay").await;
    assert_eq!(
        commands
            .create(
                None,
                owner,
                0x8A031,
                ("Account", "A billing entity\nof a customer"),
                &choice
            )
            .await
            .expect("concept: replay"),
        created
    );
    assert_eq!(
        commands
            .add(
                None,
                member,
                0x8A032,
                (1, "  A login identity "),
                &Choice::none()
            )
            .await
            .expect("concept: replay"),
        added
    );
    assert_eq!(
        commands
            .create(None, owner, 0x8A031, ("Account", "Something else"), &choice)
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        commands
            .create(None, OUTSIDER, 0x8A034, ("Account", "x"), &Choice::none())
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        commands
            .create_in(
                None,
                owner,
                Uuid::from_u128(0x8A0FE),
                0x8A035,
                ("Account", "x"),
                &Choice::none()
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        commands
            .add(None, member, 0x8A036, (9, "x"), &Choice::none())
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Invalid(NO_TARGET))
    );
    assert_eq!(
        commands
            .correct(None, owner, 0x8A037, (1, 1, 1), ("x", "y"), &Choice::none())
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict),
        "concept: a stale version conflicts"
    );
    assert_eq!(
        commands
            .correct(None, owner, 0x8A038, (1, 2, 2), ("x", "y"), &Choice::none())
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let current = commands.read(member, TOPIC).await.unwrap();
    for bad in [
        vec![statement(9, 1)],
        vec![statement(1, 2)],
        vec![material(9, 1)],
        vec![material(1, 7)],
    ] {
        assert_eq!(
            commands
                .add(
                    None,
                    member,
                    0x8A039,
                    (1, "x"),
                    &Choice {
                        snapshot: current.candidate_snapshot,
                        sources: bad.clone(),
                    }
                )
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Invalid(SOURCE_UNAVAILABLE)),
            "{bad:?}"
        );
    }
    assert_eq!(
        commands
            .add(
                None,
                member,
                0x8A039,
                (1, "x"),
                &Choice {
                    snapshot: current.candidate_snapshot.wrapping_add(1),
                    sources: vec![statement(1, 1)],
                }
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict),
        "concept: a changed candidate set conflicts"
    );
    assert_eq!(observed.count(), batches, "concept: no commit attempted");
    assert_eq!(replay(&p, "concept: replay").await.events, ledger.events);

    // Both members read the same shared content; the sources differ only by
    // what the viewer may see: the private source is the owner's alone.
    let member_read = commands.read(member, TOPIC).await.unwrap();
    let owner_read = commands.read(owner, TOPIC).await.unwrap();
    let public_in_member = handle_of(&member_read, PUBLIC_TITLE);
    let version_of =
        |text: &str, recorded_by: &str, reason: Option<&str>, sources| MeaningVersionWire {
            version: 0,
            text: text.into(),
            recorded_by: recorded_by.into(),
            reason: reason.map(Into::into),
            sources,
            correction_impact: None,
        };
    let expected = |viewer_private: bool| {
        let (public, private) = if viewer_private {
            (public_handle, Some(private_handle))
        } else {
            (public_in_member, None)
        };
        let mut first_sources = vec![
            source_wire(ConceptSourceKindWire::Statement, 1, None, 1, 1),
            source_wire(
                ConceptSourceKindWire::Material,
                public,
                Some(PUBLIC_TITLE),
                1,
                1,
            ),
        ];
        if let Some(private) = private {
            first_sources.push(source_wire(
                ConceptSourceKindWire::Material,
                private,
                Some(PRIVATE_TITLE),
                1,
                1,
            ));
        }
        let mut first = version_of(
            "A billing entity\nof a customer",
            OWNER_HANDLE,
            None,
            first_sources,
        );
        first.version = 1;
        let mut second = version_of(
            "A paying customer organisation",
            MEMBER_HANDLE,
            Some("Billing is per customer"),
            Vec::new(),
        );
        second.version = 2;
        // The correction reaches no recorded link: shown as such.
        second.correction_impact = Some(ideapot_wire::CorrectionImpactWire {
            decision: ideapot_wire::CorrectionDecisionWire::NotReached,
            claims: Vec::new(),
            wordings: Vec::new(),
            officials: Vec::new(),
            statements: Vec::new(),
            dependent_meanings: Vec::new(),
            generated_drafts: Vec::new(),
            generated_drafts_unavailable: false,
            reconsideration: None,
            change_anchor: None,
        });
        let mut login = version_of("A login identity", MEMBER_HANDLE, None, Vec::new());
        login.version = 1;
        vec![ConceptWire {
            concept: 1,
            term: "Account".into(),
            recorded_by: OWNER_HANDLE.into(),
            meanings: vec![
                MeaningWire {
                    meaning: 1,
                    current: second,
                    previous: vec![first],
                },
                MeaningWire {
                    meaning: 2,
                    current: login,
                    previous: Vec::new(),
                },
            ],
        }]
    };
    assert_eq!(owner_read.concepts, expected(true));
    assert_eq!(member_read.concepts, expected(false));
    assert_eq!(owner_read.schema_version, 1);
    assert_eq!(owner_read.topic_version, 2);
    assert_eq!(
        member_read.material_candidates,
        [ConceptMaterialCandidateWire {
            handle: public_in_member,
            title: PUBLIC_TITLE.into(),
            version: 1
        }]
    );
    let member_json = serde_json::to_string(&member_read).unwrap();
    for secret in [PRIVATE_TITLE, "Private body"] {
        assert!(
            !member_json.contains(secret),
            "concept: a private source never reaches another member"
        );
    }
    assert!(!contains_uuid(&member_json));
    assert!(!contains_uuid(&serde_json::to_string(&owner_read).unwrap()));
    for (viewer, topic_id) in [(OUTSIDER, TOPIC), (owner, Uuid::from_u128(0x8A0FE))] {
        assert_eq!(
            commands
                .read(viewer, topic_id)
                .await
                .map(|read| read.concepts.len()),
            Err(WorkbenchError::NotFound),
            "concept: outsiders and missing topics look alike"
        );
    }

    // The topic is isolated from every other: the same numbers restart on
    // the other topic's own concept stream, a statement of this topic is not
    // citable there, and a member of this topic only cannot touch it.
    let other_stream = concept_stream_id(OTHER_TOPIC);
    assert_ne!(other_stream, stream);
    let other_read = commands.read(owner, OTHER_TOPIC).await.unwrap();
    assert!(other_read.statement_candidates.is_empty());
    assert_eq!(
        commands
            .create_in(
                None,
                owner,
                OTHER_TOPIC,
                0x8A040,
                ("Account", "Elsewhere"),
                &Choice {
                    snapshot: other_read.candidate_snapshot,
                    sources: vec![statement(1, 1)]
                }
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Invalid(SOURCE_UNAVAILABLE))
    );
    let elsewhere = commands
        .create_in(
            None,
            owner,
            OTHER_TOPIC,
            0x8A041,
            ("Account", "Elsewhere"),
            &Choice::none(),
        )
        .await
        .expect("concept: other topic");
    assert_eq!(numbers(&elsewhere), (1, 1, 1));
    let other_batch = observed.last();
    assert_eq!(other_batch.events[0].header.stream_id, other_stream);
    assert_eq!(
        workbench_topic_of(&other_batch.events[0].event),
        Some(OTHER_TOPIC)
    );
    assert_eq!(p.reader.load_events(stream).await.unwrap(), concept_events);
    assert_eq!(
        p.reader.load_events(other_stream).await.unwrap(),
        other_batch.events
    );
    assert_eq!(commands.read(owner, TOPIC).await.unwrap().concepts.len(), 1);
    assert_eq!(
        commands
            .read(member, OTHER_TOPIC)
            .await
            .map(|read| read.concepts.len()),
        Err(WorkbenchError::NotFound)
    );

    // Streams and snapshot: the topic stream and the materials are exactly
    // the seed's, the concept stream belongs to the topic workbench and folds
    // to the three events.
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    replay(&p, "concept: gap free")
        .await
        .validate_gap_free()
        .unwrap();
    let snapshot = commands.snapshot().await;
    assert_eq!(snapshot.access.facts, seeded.access.facts);
    assert_eq!(
        snapshot
            .events
            .iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .cloned()
            .collect::<Vec<_>>(),
        concept_events,
        "concept: the concept stream belongs to the topic workbench"
    );
    assert!(snapshot
        .events
        .iter()
        .all(|recorded| recorded.header.stream_id != other_stream));

    // The owner's private material is withdrawn: its reference stays in the
    // stored version, but nobody reads it any more and it cannot be chosen.
    let mut withdrawal = batch(owner, 0x8A070, &[(PRIVATE, 1, 1)]);
    withdrawal.content_writes = vec![ContentWrite {
        reference: reference(0x60),
        body: "Not usable".into(),
    }];
    officialization_events(
        &mut withdrawal,
        vec![DomainEvent::MaterialWithdrawn(crate::MaterialWithdrawn {
            schema_version: 1,
            material_id: PRIVATE,
            topic_id: TOPIC,
            withdrawn_by: owner,
            reason: reference(0x60),
        })],
    );
    p.commit
        .commit(withdrawal)
        .await
        .expect("concept: withdrawal");
    let owner_after = commands.read(owner, TOPIC).await.unwrap();
    let mut shown: Vec<_> = owner_after.concepts[0].meanings[0].previous[0]
        .sources
        .iter()
        .map(|source| (source.kind, source.title.clone()))
        .collect();
    shown.sort_by_key(|(kind, _)| *kind as u8);
    assert_eq!(
        shown,
        [
            (ConceptSourceKindWire::Statement, None),
            (
                ConceptSourceKindWire::Material,
                Some(PUBLIC_TITLE.to_owned())
            )
        ]
    );
    assert_eq!(titles(&owner_after), [PUBLIC_TITLE.to_owned()]);
    assert!(!serde_json::to_string(&owner_after)
        .unwrap()
        .contains(PRIVATE_TITLE));
    // The member's read is exactly what it was.
    assert_eq!(
        commands.read(member, TOPIC).await.unwrap().concepts,
        member_read.concepts
    );
    assert_eq!(
        commands
            .add(
                None,
                owner,
                0x8A042,
                (1, "x"),
                &Choice {
                    snapshot: owner_after.candidate_snapshot,
                    sources: vec![material(private_handle.max(2), 1)]
                }
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Invalid(SOURCE_UNAVAILABLE))
    );

    // A command judged on a snapshot taken before a competing concept write
    // conflicts on the concept stream and writes nothing; retried, the same
    // command is judged on fresh facts and gets the next meaning number.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x8A200, 0x8A200);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    commands
        .create(None, owner, 0x8A081, ("Account", "First"), &Choice::none())
        .await
        .expect("concept: race fixture");
    let pinned = commands.snapshot().await;
    commands
        .add(None, owner, 0x8A082, (1, "Competing"), &Choice::none())
        .await
        .expect("concept: competing add");
    let before = replay(&p, "concept: concept conflict").await;
    assert_eq!(
        commands
            .add(
                Some(pinned.clone()),
                member,
                0x8A083,
                (1, "Late"),
                &Choice::none()
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(declarations(&failed), [(TOPIC, 2), (stream, 1)].into());
    assert_eq!(
        replay(&p, "concept: concept conflict").await.events,
        before.events
    );
    for write in &failed.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }
    assert!(p
        .commit
        .lookup_idempotent(&failed.idempotency.key, failed.idempotency.request_digest)
        .await
        .unwrap()
        .is_none());
    let retried = commands
        .add(None, member, 0x8A083, (1, "Late"), &Choice::none())
        .await
        .expect("concept: retried add");
    assert_eq!(numbers(&retried), (1, 3, 1));
    assert_eq!(
        declarations(&observed.last()),
        [(TOPIC, 2), (stream, 2)].into()
    );

    // Without sources an unrelated topic write after the judged snapshot is
    // no conflict (no topic-wide guard); with a chosen source the whole topic
    // is guarded and the same write conflicts.
    let pinned = commands.snapshot().await;
    let candidates = commands.read(member, TOPIC).await.unwrap();
    compete_with_material(&p, owner, 0x8A090).await;
    let ok = commands
        .add(
            Some(pinned.clone()),
            member,
            0x8A084,
            (1, "Unrelated activity"),
            &Choice::none(),
        )
        .await
        .expect("concept: an unrelated write does not conflict");
    assert_eq!(numbers(&ok), (1, 4, 1));
    assert!(observed.last().topic_guard.is_none());
    let pinned = commands.snapshot().await;
    let candidates_after = commands.read(member, TOPIC).await.unwrap();
    assert_ne!(
        candidates.candidate_snapshot, candidates_after.candidate_snapshot,
        "concept: a new public material changes the candidate set"
    );
    compete_with_material_again(&p, owner).await;
    let before = replay(&p, "concept: guard conflict").await;
    assert_eq!(
        commands
            .add(
                Some(pinned),
                member,
                0x8A085,
                (1, "Guarded"),
                &Choice {
                    snapshot: candidates_after.candidate_snapshot,
                    sources: vec![material(handle_of(&candidates_after, PUBLIC_TITLE), 1)],
                }
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(matches!(
        failed.topic_guard.as_ref().map(|guard| &guard.scope),
        Some(TopicSnapshotGuardScope::All)
    ));
    assert_eq!(
        replay(&p, "concept: guard conflict").await.events,
        before.events
    );
    for write in &failed.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }

    // A member removed after the judged snapshot cannot commit: the topic
    // stream expectation conflicts and nothing is written; the removed
    // member's earlier command is then refused before any replay.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x8A300, 0x8A300);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    let kept = commands
        .create(None, member, 0x8A091, ("Account", "Kept"), &Choice::none())
        .await
        .expect("concept: membership fixture");
    assert_eq!(numbers(&kept), (1, 1, 1));
    let pinned = commands.snapshot().await;
    let mut removal = batch(owner, 0x8A0A0, &[(TOPIC, 2, 1)]);
    removal.content_writes.clear();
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
        .expect("concept: competing removal");
    let before = replay(&p, "concept: membership conflict").await;
    assert_eq!(
        commands
            .correct(
                Some(pinned),
                member,
                0x8A092,
                (1, 1, 1),
                ("Changed", "Why"),
                &Choice::none()
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(declarations(&failed), [(TOPIC, 2), (stream, 1)].into());
    assert_eq!(
        replay(&p, "concept: membership conflict").await.events,
        before.events
    );
    for write in &failed.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }
    let batches = observed.count();
    assert_eq!(
        commands
            .create(None, member, 0x8A091, ("Account", "Kept"), &Choice::none())
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::NotFound),
        "concept: a removed member's retry is not replayed"
    );
    assert_eq!(observed.count(), batches, "concept: no commit attempted");
    assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 1);
    // The removed author reads as a former member to everyone left.
    assert_eq!(
        commands.read(owner, TOPIC).await.unwrap().concepts[0].recorded_by,
        "a former member"
    );

    // A source-choosing added meaning and correction declare the cited
    // streams at their judged versions and hold the topic-wide guard, on every
    // backend; their identical retries stay the original receipts after the
    // candidate set changed.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x8A500, 0x8A500);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    assert_eq!(commands.statement(member, 0x8A0C0).await, 1);
    commands
        .create(None, owner, 0x8A0C1, ("Account", "First"), &Choice::none())
        .await
        .expect("concept: source fixture");
    // Each member chooses from their own candidate set.
    let read = commands.read(member, TOPIC).await.unwrap();
    let owner_read = commands.read(owner, TOPIC).await.unwrap();
    let both = vec![statement(1, 1), material(handle_of(&read, PUBLIC_TITLE), 1)];
    let choice = Choice {
        snapshot: read.candidate_snapshot,
        sources: both.clone(),
    };
    let head = commands.head().await;
    let added = commands
        .add(None, member, 0x8A0C2, (1, "Second"), &choice)
        .await
        .expect("concept: sourced add");
    assert_eq!(numbers(&added), (1, 2, 1));
    let added_batch = observed.last();
    assert_eq!(
        declarations(&added_batch),
        [(TOPIC, 2), (stream, 1), (relay, 1), (PUBLIC, 1)].into()
    );
    let guard = added_batch.topic_guard.as_ref().expect("concept: guard");
    assert_eq!(guard.snapshot_position, head);
    assert!(matches!(guard.scope, TopicSnapshotGuardScope::All));
    assert_eq!(
        added_batch.idempotency.request_digest,
        add_digest(1, "Second", read.candidate_snapshot, &both)
    );
    assert_header(&added_batch, member, 0x8A0C2);
    let sourced_correction = Choice {
        snapshot: owner_read.candidate_snapshot,
        sources: vec![material(handle_of(&owner_read, PUBLIC_TITLE), 1)],
    };
    let head = commands.head().await;
    let corrected = commands
        .correct(
            None,
            owner,
            0x8A0C3,
            (1, 1, 1),
            ("First, corrected", "Why"),
            &sourced_correction,
        )
        .await
        .expect("concept: sourced correction");
    assert_eq!(numbers(&corrected), (1, 1, 2));
    let corrected_batch = observed.last();
    assert_eq!(
        declarations(&corrected_batch),
        [(TOPIC, 2), (stream, 2), (PUBLIC, 1)].into()
    );
    let guard = corrected_batch
        .topic_guard
        .as_ref()
        .expect("concept: guard");
    assert_eq!(guard.snapshot_position, head);
    assert!(matches!(guard.scope, TopicSnapshotGuardScope::All));
    assert_eq!(
        corrected_batch.idempotency.request_digest,
        correct_digest(
            (1, 1, 1),
            "First, corrected",
            "Why",
            owner_read.candidate_snapshot,
            &sourced_correction.sources
        )
    );
    assert_eq!(
        p.reader.load_events(stream).await.unwrap().len(),
        3,
        "concept: one event per command"
    );
    // The candidate set changes; the identical retries are served from the
    // receipts, before any source is resolved, with no commit attempted.
    compete_with_material(&p, owner, 0x8A0C4).await;
    assert_ne!(
        commands
            .read(owner, TOPIC)
            .await
            .unwrap()
            .candidate_snapshot,
        read.candidate_snapshot
    );
    let batches = observed.count();
    assert_eq!(
        commands
            .add(None, member, 0x8A0C2, (1, "Second"), &choice)
            .await
            .expect("concept: sourced replay"),
        added
    );
    assert_eq!(
        commands
            .correct(
                None,
                owner,
                0x8A0C3,
                (1, 1, 1),
                ("First, corrected", "Why"),
                &sourced_correction
            )
            .await
            .expect("concept: sourced replay"),
        corrected
    );
    assert_eq!(observed.count(), batches, "concept: no commit attempted");
    assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 3);

    // Every fault rolls back the whole creation (with a source guard), the
    // whole added meaning and the whole correction, content and receipt
    // included.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x8A400, 0x8A400);
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let capturing = Commands {
            p: &p,
            commit: &capture,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        let read = capturing.read(member, TOPIC).await.unwrap();
        let cited = Choice {
            snapshot: read.candidate_snapshot,
            sources: vec![material(handle_of(&read, PUBLIC_TITLE), 1)],
        };
        assert_eq!(
            capturing
                .create(None, member, 0x8A0B1, ("Account", "Kept"), &cited)
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let first = capture.last();
        assert_eq!((first.events.len(), first.content_writes.len()), (1, 2));
        assert!(first.topic_guard.is_some());
        rolled_back(h, &p, &first, stage).await;
        assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 1);
        assert_eq!(
            capturing
                .add(None, owner, 0x8A0B2, (1, "Second"), &Choice::none())
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let second = capture.last();
        assert_eq!((second.events.len(), second.content_writes.len()), (1, 1));
        rolled_back(h, &p, &second, stage).await;
        assert_eq!(
            capturing
                .correct(
                    None,
                    owner,
                    0x8A0B3,
                    (1, 1, 1),
                    ("Fixed", "Why"),
                    &Choice::none()
                )
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let third = capture.last();
        assert_eq!((third.events.len(), third.content_writes.len()), (1, 2));
        assert_eq!(declarations(&third), [(TOPIC, 2), (stream, 2)].into());
        rolled_back(h, &p, &third, stage).await;
        assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 3);
        replay(&p, "concept: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "concept: created added corrected sources_guarded sourced_add_correct_replay attributed replay digest_conflict not_member stale_version bad_sources candidate_conflict private_source_owner_only isolated withdrawn_source concept_conflict unrelated_write_ok guard_conflict membership_conflict replay_authorized rollback\n",
    );
}

/// A second competing material registration (another stream).
async fn compete_with_material_again(p: &PersistencePorts, owner: Uuid) {
    let late = Uuid::from_u128(0x8A013);
    let mut batch = batch(owner, 0x8A095, &[(late, 0, 1)]);
    batch.content_writes = vec![
        ContentWrite {
            reference: reference(0x52),
            body: "Later notes".into(),
        },
        ContentWrite {
            reference: reference(0x53),
            body: "Later body".into(),
        },
    ];
    officialization_events(
        &mut batch,
        vec![DomainEvent::MaterialRegistered(crate::MaterialRegistered {
            schema_version: 1,
            material_id: late,
            topic_id: TOPIC,
            title: reference(0x52),
            body: reference(0x53),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience: crate::MaterialAudience::TopicMembers,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        })],
    );
    p.commit
        .commit(batch)
        .await
        .expect("concept: second competing material");
}

// ── epic 7 entry 6: relations between meanings and links to targets ────────

use crate::agreement::{decision_stream_id, official_stream_id};
use crate::{
    correct_link, correct_relation, record_link, record_relation, retract_link, retract_relation,
    CorrectLinkRequest, CorrectRelationRequest, LinkReceipt, LinkTarget, MeaningEnd,
    MeaningLinkCorrected, MeaningLinkRecorded, MeaningLinkRetracted, RecordLinkRequest,
    RecordRelationRequest, RelationCorrected, RelationReceipt, RelationRecorded, RelationRetracted,
    RelationType, RetractLinkRequest, RetractRelationRequest,
};
use ideapot_wire::{LinkTargetChoiceWire, LinkTargetKindWire, MeaningEndWire, RelationTypeWire};

const CLAIM_A: Uuid = Uuid::from_u128(0x8A0D0);
const CLAIM_B: Uuid = Uuid::from_u128(0x8A0D1);
const OWNER_AGREE: Uuid = Uuid::from_u128(0x8A0D2);
const CONDITION: &str = "Only while billing is monthly";
const CLAIM_A_BODY: &str = "Accounts are billing entities";
const CLAIM_B_BODY: &str = "Orders are never deleted";
const WORDING: &str = "Pilot with two teams";
const SELF_RELATION: MessageCodeWire = MessageCodeWire::MeaningSelfRelation;
const DUPLICATE_RELATION: MessageCodeWire = MessageCodeWire::RelationExists;
const DUPLICATE_LINK: MessageCodeWire = MessageCodeWire::LinkExists;
const RETRACTED: MessageCodeWire = MessageCodeWire::RecordRetracted;
const NO_RELATION: MessageCodeWire = MessageCodeWire::RelationNotInTopic;
const TARGET_UNAVAILABLE: MessageCodeWire = MessageCodeWire::TargetUnavailable;

fn end(concept: u64, meaning: u64, version: u64) -> MeaningEndWire {
    MeaningEndWire {
        concept,
        meaning,
        version,
    }
}

fn domain_end(end: MeaningEndWire) -> MeaningEnd {
    MeaningEnd {
        concept: end.concept,
        meaning: end.meaning,
        version: end.version,
    }
}

fn digest_end(hasher: &mut Sha256, end: MeaningEndWire) {
    hasher.update(end.concept.to_be_bytes());
    hasher.update(end.meaning.to_be_bytes());
    hasher.update(end.version.to_be_bytes());
}

fn digest_condition(hasher: &mut Sha256, condition: Option<&str>) {
    match condition {
        Some(text) => {
            hasher.update([1u8]);
            lp(hasher, text);
        }
        None => hasher.update([0u8]),
    }
}

fn type_byte(relation_type: RelationTypeWire) -> u8 {
    match relation_type {
        RelationTypeWire::DependsOn => 1,
        RelationTypeWire::Disputes => 2,
        RelationTypeWire::RelatedTo => 3,
    }
}

fn digest_target(hasher: &mut Sha256, target: LinkTargetChoiceWire, snapshot: u64) {
    hasher.update([match target.kind {
        LinkTargetKindWire::Claim => 1u8,
        LinkTargetKindWire::Decision => 2u8,
        LinkTargetKindWire::Official => 3u8,
        LinkTargetKindWire::Statement => 4u8,
    }]);
    hasher.update(target.handle.to_be_bytes());
    hasher.update(target.version.to_be_bytes());
    hasher.update(snapshot.to_be_bytes());
}

/// Independent oracle of the record-relation digest bytes.
fn record_relation_digest(
    (from, to): (MeaningEndWire, MeaningEndWire),
    relation_type: RelationTypeWire,
    condition: Option<&str>,
    choice: &Choice,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-record-relation-v1");
    hasher.update(TOPIC.as_bytes());
    digest_end(&mut hasher, from);
    digest_end(&mut hasher, to);
    hasher.update([type_byte(relation_type)]);
    digest_condition(&mut hasher, condition);
    sources_digest(&mut hasher, choice.snapshot, &choice.sources);
    hasher.finalize().into()
}

fn correct_relation_digest(
    (relation, version): (u64, u64),
    (from, to): (MeaningEndWire, MeaningEndWire),
    relation_type: RelationTypeWire,
    (condition, reason): (Option<&str>, &str),
    choice: &Choice,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-correct-relation-v1");
    hasher.update(TOPIC.as_bytes());
    hasher.update(relation.to_be_bytes());
    hasher.update(version.to_be_bytes());
    digest_end(&mut hasher, from);
    digest_end(&mut hasher, to);
    hasher.update([type_byte(relation_type)]);
    digest_condition(&mut hasher, condition);
    lp(&mut hasher, reason);
    sources_digest(&mut hasher, choice.snapshot, &choice.sources);
    hasher.finalize().into()
}

fn retract_relation_digest((relation, version): (u64, u64), reason: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-retract-relation-v1");
    hasher.update(TOPIC.as_bytes());
    hasher.update(relation.to_be_bytes());
    hasher.update(version.to_be_bytes());
    lp(&mut hasher, reason);
    hasher.finalize().into()
}

fn record_link_digest(
    meaning: MeaningEndWire,
    (target, target_snapshot): (LinkTargetChoiceWire, u64),
    condition: Option<&str>,
    choice: &Choice,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-record-link-v1");
    hasher.update(TOPIC.as_bytes());
    digest_end(&mut hasher, meaning);
    digest_target(&mut hasher, target, target_snapshot);
    digest_condition(&mut hasher, condition);
    sources_digest(&mut hasher, choice.snapshot, &choice.sources);
    hasher.finalize().into()
}

fn correct_link_digest(
    (link, link_snapshot, version): (u64, u64, u64),
    meaning: MeaningEndWire,
    (target, target_snapshot): (LinkTargetChoiceWire, u64),
    (condition, reason): (Option<&str>, &str),
    choice: &Choice,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-correct-link-v1");
    hasher.update(TOPIC.as_bytes());
    hasher.update(link.to_be_bytes());
    hasher.update(link_snapshot.to_be_bytes());
    hasher.update(version.to_be_bytes());
    digest_end(&mut hasher, meaning);
    digest_target(&mut hasher, target, target_snapshot);
    digest_condition(&mut hasher, condition);
    lp(&mut hasher, reason);
    sources_digest(&mut hasher, choice.snapshot, &choice.sources);
    hasher.finalize().into()
}

fn retract_link_digest((link, link_snapshot, version): (u64, u64, u64), reason: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"concept-retract-link-v1");
    hasher.update(TOPIC.as_bytes());
    hasher.update(link.to_be_bytes());
    hasher.update(link_snapshot.to_be_bytes());
    hasher.update(version.to_be_bytes());
    lp(&mut hasher, reason);
    hasher.finalize().into()
}

/// What a relation or link command is sent with besides its own fields.
struct Relate<'a> {
    pinned: Option<WorkbenchSnapshot>,
    who: Uuid,
    command: u128,
    choice: &'a Choice,
}

impl Commands<'_> {
    fn ports<'b>(&'b self, reads: &'b NamedWorkbench) -> TopicCommandPorts<'b> {
        TopicCommandPorts {
            commit: self.commit,
            reads,
            ids: self.ids,
            clock: self.clock.as_ref(),
        }
    }

    async fn relate(
        &self,
        with: Relate<'_>,
        (from, to): (MeaningEndWire, MeaningEndWire),
        relation_type: RelationTypeWire,
        condition: &str,
    ) -> Result<RelationReceipt, WorkbenchError> {
        let reads = self.named(with.pinned);
        record_relation(
            &self.ports(&reads),
            &human(with.who),
            RecordRelationRequest {
                topic_id: TOPIC,
                command_id: fixture_uuid(with.command),
                from,
                to,
                relation_type,
                condition: condition.into(),
                candidate_snapshot: with.choice.snapshot,
                sources: with.choice.sources.clone(),
            },
        )
        .await
    }

    async fn correct_relation(
        &self,
        with: Relate<'_>,
        (relation, version): (u64, u64),
        (from, to): (MeaningEndWire, MeaningEndWire),
        relation_type: RelationTypeWire,
        (condition, reason): (&str, &str),
    ) -> Result<RelationReceipt, WorkbenchError> {
        let reads = self.named(with.pinned);
        correct_relation(
            &self.ports(&reads),
            &human(with.who),
            CorrectRelationRequest {
                topic_id: TOPIC,
                command_id: fixture_uuid(with.command),
                relation,
                version,
                from,
                to,
                relation_type,
                condition: condition.into(),
                reason: reason.into(),
                candidate_snapshot: with.choice.snapshot,
                sources: with.choice.sources.clone(),
            },
        )
        .await
    }

    async fn retract_relation(
        &self,
        with: Relate<'_>,
        (relation, version): (u64, u64),
        reason: &str,
    ) -> Result<RelationReceipt, WorkbenchError> {
        let reads = self.named(with.pinned);
        retract_relation(
            &self.ports(&reads),
            &human(with.who),
            RetractRelationRequest {
                topic_id: TOPIC,
                command_id: fixture_uuid(with.command),
                relation,
                version,
                reason: reason.into(),
            },
        )
        .await
    }

    async fn link(
        &self,
        with: Relate<'_>,
        meaning: MeaningEndWire,
        (target, target_snapshot): (LinkTargetChoiceWire, u64),
        condition: &str,
    ) -> Result<LinkReceipt, WorkbenchError> {
        let reads = self.named(with.pinned);
        record_link(
            &self.ports(&reads),
            &human(with.who),
            RecordLinkRequest {
                topic_id: TOPIC,
                command_id: fixture_uuid(with.command),
                meaning,
                target,
                target_snapshot,
                condition: condition.into(),
                candidate_snapshot: with.choice.snapshot,
                sources: with.choice.sources.clone(),
            },
        )
        .await
    }

    async fn correct_link(
        &self,
        with: Relate<'_>,
        (link, link_snapshot, version): (u64, u64, u64),
        meaning: MeaningEndWire,
        (target, target_snapshot): (LinkTargetChoiceWire, u64),
        reason: &str,
    ) -> Result<LinkReceipt, WorkbenchError> {
        let reads = self.named(with.pinned);
        correct_link(
            &self.ports(&reads),
            &human(with.who),
            CorrectLinkRequest {
                topic_id: TOPIC,
                command_id: fixture_uuid(with.command),
                link,
                link_snapshot,
                version,
                meaning,
                target,
                target_snapshot,
                condition: String::new(),
                reason: reason.into(),
                candidate_snapshot: with.choice.snapshot,
                sources: with.choice.sources.clone(),
            },
        )
        .await
    }

    async fn retract_link(
        &self,
        with: Relate<'_>,
        (link, link_snapshot, version): (u64, u64, u64),
        reason: &str,
    ) -> Result<LinkReceipt, WorkbenchError> {
        let reads = self.named(with.pinned);
        retract_link(
            &self.ports(&reads),
            &human(with.who),
            RetractLinkRequest {
                topic_id: TOPIC,
                command_id: fixture_uuid(with.command),
                link,
                link_snapshot,
                version,
                reason: reason.into(),
            },
        )
        .await
    }
}

fn plain(who: Uuid, command: u128, choice: &Choice) -> Relate<'_> {
    Relate {
        pinned: None,
        who,
        command,
        choice,
    }
}

fn pinned_by<'a>(
    pinned: &WorkbenchSnapshot,
    who: Uuid,
    command: u128,
    choice: &'a Choice,
) -> Relate<'a> {
    Relate {
        pinned: Some(pinned.clone()),
        who,
        command,
        choice,
    }
}

fn target_of(
    read: &ConceptsWire,
    kind: LinkTargetKindWire,
    text: Option<&str>,
) -> (LinkTargetChoiceWire, u64) {
    let candidate = read
        .target_candidates
        .iter()
        .find(|candidate| {
            candidate.kind == kind && (text.is_none() || candidate.text.as_deref() == text)
        })
        .expect("concept relations: a target candidate");
    (
        LinkTargetChoiceWire {
            kind,
            handle: candidate.handle,
            version: candidate.version,
        },
        read.target_snapshot,
    )
}

/// Raw fixture at topic version 3: the owner opens the topic, admits the
/// member and relates itself; the owner registers a topic-members material
/// "Pilot log" and an Only-me material "Owner private notes"; two claims
/// (the first a conditional assumption with a condition), decision wording v1
/// with its conditions and uncertainty, the owner's agreement and official
/// version 1.
async fn seed_relations(p: &PersistencePorts, owner: Uuid, member: Uuid) {
    seed_relations_with(p, owner, member, None).await;
}

/// [`seed_relations`] with the premises decision wording v1 links.
async fn seed_relations_with(
    p: &PersistencePorts,
    owner: Uuid,
    member: Uuid,
    premises: Option<Vec<Uuid>>,
) {
    let decision = decision_stream_id(TOPIC);
    let mut seed = batch(
        owner,
        0x8A150,
        &[
            (TOPIC, 0, 3),
            (PUBLIC, 0, 1),
            (PRIVATE, 0, 1),
            (CLAIM_A, 0, 1),
            (CLAIM_B, 0, 1),
            (decision, 0, 1),
            (OWNER_AGREE, 0, 1),
            (official_stream_id(TOPIC), 0, 1),
        ],
    );
    seed.content_writes = [
        "Concept relations pilot",
        "Agree what the words mean",
        "Owns the glossary",
        PUBLIC_TITLE,
        "Day one notes",
        PRIVATE_TITLE,
        "Private body",
        CLAIM_A_BODY,
        CLAIM_B_BODY,
        "Only for paying customers",
        WORDING,
        "Only reversible steps",
        "Staffing is unknown",
        "Agreed on the pilot",
    ]
    .into_iter()
    .enumerate()
    .map(|(counter, body)| ContentWrite {
        reference: reference(counter as u128),
        body: body.into(),
    })
    .collect();
    let registered = |material_id, title: u128, body: u128, audience| {
        DomainEvent::MaterialRegistered(crate::MaterialRegistered {
            schema_version: 1,
            material_id,
            topic_id: TOPIC,
            title: reference(title),
            body: reference(body),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            audience,
            registered_by: owner,
            attachment: None,
            offline: None,
            connector: None,
        })
    };
    let claim = |claim_id: Uuid, body: u128, state, condition: Option<u128>| {
        DomainEvent::ClaimRecorded(crate::ClaimRecorded {
            proposal_origin: None,
            schema_version: 1,
            claim_id,
            topic_id: TOPIC,
            body: reference(body),
            form: crate::ContributionForm::Claim,
            state,
            evidence: vec![],
            condition: condition.map(reference),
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
            registered(PUBLIC, 3, 4, crate::MaterialAudience::TopicMembers),
            registered(PRIVATE, 5, 6, crate::MaterialAudience::Registrant),
            claim(
                CLAIM_A,
                7,
                crate::EpistemicState::ConditionalAssumption,
                Some(9),
            ),
            claim(CLAIM_B, 8, crate::EpistemicState::Uncertainty, None),
            DomainEvent::DecisionProposed(crate::DecisionProposed {
                schema_version: 1,
                decision_id: decision,
                topic_id: TOPIC,
                topic_version: 3,
                wording: reference(10),
                conditions: Some(reference(11)),
                uncertainty: Some(reference(12)),
                proposed_by: owner,
                premises,
            }),
            DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
                schema_version: 1,
                statement_id: OWNER_AGREE,
                decision_id: decision,
                topic_id: TOPIC,
                member: owner,
                wording_version: 1,
                topic_version: 3,
                position: crate::DecisionPosition::Agree,
                reason: reference(13),
                audience: crate::StatementAudience::Holder,
            }),
            DomainEvent::DecisionOfficialized(crate::DecisionOfficialized {
                schema_version: 1,
                official_version: 1,
                decision_id: decision,
                topic_id: TOPIC,
                wording_version: 1,
                topic_version: 3,
                wording: reference(10),
                conditions: Some(reference(11)),
                uncertainty: Some(reference(12)),
                agreements: vec![crate::OfficialAgreement {
                    member: owner,
                    statement_id: OWNER_AGREE,
                }],
                officialized_by: owner,
            }),
        ],
    );
    for recorded in &mut seed.events {
        recorded.header.recorded_at = NOW_MICROS - 1_000_000;
    }
    p.commit
        .commit(seed)
        .await
        .expect("concept relations: seed");
}

/// A raw review of claim `claim` at its stream version, keeping its state.
async fn review_claim(
    p: &PersistencePorts,
    owner: Uuid,
    identity: u128,
    claim: Uuid,
    version: u64,
) {
    let mut raw = batch(owner, identity, &[(claim, version, 1)]);
    raw.content_writes = vec![ContentWrite {
        reference: reference(0x70 + identity - 0x8A1A0),
        body: "Checked again".into(),
    }];
    officialization_events(
        &mut raw,
        vec![DomainEvent::ClaimReviewed(crate::ClaimReviewed {
            schema_version: 1,
            claim_id: claim,
            topic_id: TOPIC,
            state: crate::EpistemicState::IfPremise,
            evidence: vec![],
            condition: None,
            result: reference(0x70 + identity - 0x8A1A0),
            reviewer: owner,
            interprets: None,
        })],
    );
    p.commit
        .commit(raw)
        .await
        .expect("concept relations: review");
}

/// A competing new claim after a judged snapshot: a new candidate no
/// declared stream shows.
async fn compete_with_claim(p: &PersistencePorts, owner: Uuid, identity: u128) {
    let claim = Uuid::from_u128(identity + 0x1000);
    let mut raw = batch(owner, identity, &[(claim, 0, 1)]);
    raw.content_writes = vec![ContentWrite {
        reference: reference(0x80 + identity - 0x8A1B0),
        body: "A late claim".into(),
    }];
    officialization_events(
        &mut raw,
        vec![DomainEvent::ClaimRecorded(crate::ClaimRecorded {
            schema_version: 1,
            proposal_origin: None,
            claim_id: claim,
            topic_id: TOPIC,
            body: reference(0x80 + identity - 0x8A1B0),
            form: crate::ContributionForm::Claim,
            state: crate::EpistemicState::Uncertainty,
            evidence: vec![],
            condition: None,
            scope: None,
            review_result: None,
            contributor: owner,
            interprets: None,
        })],
    );
    p.commit
        .commit(raw)
        .await
        .expect("concept relations: late claim");
}

fn relation_row(read: &ConceptsWire, relation: u64) -> &ideapot_wire::RelationWire {
    read.relations
        .iter()
        .find(|row| row.relation == relation)
        .expect("concept relations: a relation row")
}

pub(super) async fn concept_relations(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let stream = concept_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));

    let p = h.fresh().await;
    seed_relations(&p, owner, member).await;
    seed_other(&p, owner).await;
    let ids = FakeId::new(0x8A600, 0x8A600);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    let none = Choice::none();
    assert_eq!(commands.statement(member, 0x8A1C0).await, 1);
    // Concept 1 meaning 1 (owner) and concept 2 meaning 2 (member), plus
    // meaning 3 under concept 1.
    commands
        .create(None, owner, 0x8A1C1, ("Account", "A billing entity"), &none)
        .await
        .expect("concept relations: concept 1");
    commands
        .create(None, member, 0x8A1C2, ("Order", "A purchase"), &none)
        .await
        .expect("concept relations: concept 2");
    commands
        .add(None, member, 0x8A1C3, (1, "A login identity"), &none)
        .await
        .expect("concept relations: meaning 3");
    assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 3);

    let env = Env {
        p: &p,
        commands: &commands,
        observed: &observed,
        owner,
        member,
    };
    // Each phase is its own boxed future: a debug build gives one large
    // scenario a poll frame too big for a test thread's stack.
    let mut facts = Box::pin(relations_phase(env)).await;
    Box::pin(links_phase(env)).await;
    Box::pin(replay_phase(env, &facts)).await;
    Box::pin(viewers_phase(env, &mut facts)).await;
    Box::pin(moves_phase(env, &facts)).await;
    Box::pin(competition_phase(env)).await;
    Box::pin(concept_stream_phase(env)).await;
    Box::pin(isolation_phase(env)).await;
    Box::pin(membership_phase(h, owner, member, &clock)).await;
    Box::pin(rollback_phase(h, owner, member, &clock)).await;
    transcript.push_str(
        "concept_relations: relation_record_correct_retract duplicate_self reverse_cycle link_four_targets link_correct_retract guards_all_for_targets retraction_no_guard replay_authorized digest_conflict viewer_private_source target_changed review_conflict new_candidate_conflict concept_conflict isolated withdrawn_source membership_conflict rollback\n",
    );
}

/// What the later phases of the relations scenario read back from the first.
struct Facts {
    ends: (MeaningEndWire, MeaningEndWire),
    sourced: Choice,
    recorded: RelationReceipt,
    corrected: RelationReceipt,
    retracted: RelationReceipt,
    owner_target_snapshot: u64,
}

/// The store, the commands over it and the two members the phases share.
#[derive(Clone, Copy)]
struct Env<'a> {
    p: &'a PersistencePorts,
    commands: &'a Commands<'a>,
    observed: &'a ObservedCommit,
    owner: Uuid,
    member: Uuid,
}

async fn relations_phase(env: Env<'_>) -> Facts {
    let Env {
        p: _,
        commands,
        observed,
        owner,
        member,
    } = env;
    let stream = concept_stream_id(TOPIC);
    let relay = client_relay_stream_id(TOPIC);
    let none = Choice::none();
    // ── relations ──────────────────────────────────────────────────────────
    let owner_read = commands.read(owner, TOPIC).await.unwrap();
    assert!(owner_read.relations.is_empty() && owner_read.links.is_empty());
    let public_handle = owner_read
        .material_candidates
        .iter()
        .find(|candidate| candidate.title == PUBLIC_TITLE)
        .expect("concept relations: public candidate")
        .handle;
    let private_handle = owner_read
        .material_candidates
        .iter()
        .find(|candidate| candidate.title == PRIVATE_TITLE)
        .expect("concept relations: private candidate")
        .handle;
    let sources = vec![
        statement(1, 1),
        material(public_handle, 1),
        material(private_handle, 1),
    ];
    let sourced = Choice {
        snapshot: owner_read.candidate_snapshot,
        sources: sources.clone(),
    };
    let ends = (end(1, 1, 1), end(2, 2, 1));
    let head = commands.head().await;
    let recorded = commands
        .relate(
            plain(owner, 0x8A1D0, &sourced),
            ends,
            RelationTypeWire::DependsOn,
            &format!("  {CONDITION} "),
        )
        .await
        .expect("concept relations: record");
    assert_eq!((recorded.relation, recorded.version), (1, 1));
    assert!(!recorded.cursor.is_empty());
    let batch_one = observed.last();
    assert_eq!(
        declarations(&batch_one),
        [
            (TOPIC, 3),
            (stream, 3),
            (relay, 1),
            (PUBLIC, 1),
            (PRIVATE, 1)
        ]
        .into(),
        "concept relations: cited streams at their judged versions"
    );
    let guard = batch_one
        .topic_guard
        .as_ref()
        .expect("concept relations: a source-choosing relation holds the guard");
    assert_eq!(guard.snapshot_position, head);
    assert!(matches!(guard.scope, TopicSnapshotGuardScope::All));
    assert_eq!(batch_one.events.len(), 1);
    assert_eq!(
        batch_one.idempotency.key,
        key(owner, "RecordRelation", 0x8A1D0)
    );
    assert_eq!(
        batch_one.idempotency.request_digest,
        record_relation_digest(ends, RelationTypeWire::DependsOn, Some(CONDITION), &sourced)
    );
    let DomainEvent::Concept(ConceptEvent::RelationRecorded(event)) = &batch_one.events[0].event
    else {
        panic!("concept relations: a relation event");
    };
    let condition_ref = event.condition.clone().expect("a condition body");
    assert_eq!(
        written(&batch_one),
        [(condition_ref.clone(), CONDITION.to_owned())]
    );
    assert_eq!(
        event,
        &RelationRecorded {
            topic_id: TOPIC,
            topic_version: 3,
            relation: 1,
            version: 1,
            from: domain_end(ends.0),
            to: domain_end(ends.1),
            relation_type: RelationType::DependsOn,
            condition: Some(condition_ref.clone()),
            author: owner,
            sources: vec![
                ConceptSource::ClientStatement {
                    statement: 1,
                    version: 1
                },
                ConceptSource::Material {
                    material_id: PUBLIC,
                    version: 1
                },
                ConceptSource::Material {
                    material_id: PRIVATE,
                    version: 1
                },
            ],
        }
    );
    assert_eq!(batch_one.events[0].header.stream_id, stream);
    assert_eq!(
        batch_one.events[0].header.payload,
        canonicalize(&batch_one.events[0].event)
    );
    assert_eq!(workbench_topic_of(&batch_one.events[0].event), Some(TOPIC));

    // Another member corrects it without sources: topic and concept streams
    // only, no guard; the whole value is replaced.
    let corrected = commands
        .correct_relation(
            plain(member, 0x8A1D1, &none),
            (1, 1),
            ends,
            RelationTypeWire::Disputes,
            ("", "They actually disagree"),
        )
        .await
        .expect("concept relations: correct");
    assert_eq!((corrected.relation, corrected.version), (1, 2));
    let batch_two = observed.last();
    assert!(batch_two.topic_guard.is_none());
    assert_eq!(declarations(&batch_two), [(TOPIC, 3), (stream, 4)].into());
    assert_eq!(
        batch_two.idempotency.request_digest,
        correct_relation_digest(
            (1, 1),
            ends,
            RelationTypeWire::Disputes,
            (None, "They actually disagree"),
            &none
        )
    );
    let DomainEvent::Concept(ConceptEvent::RelationCorrected(event)) = &batch_two.events[0].event
    else {
        panic!("concept relations: a relation correction");
    };
    assert_eq!(
        event,
        &RelationCorrected {
            topic_id: TOPIC,
            topic_version: 3,
            relation: 1,
            previous_version: 1,
            version: 2,
            from: domain_end(ends.0),
            to: domain_end(ends.1),
            relation_type: RelationType::Disputes,
            condition: None,
            reason: event.reason.clone(),
            author: member,
            sources: Vec::new(),
        }
    );
    assert_eq!(
        written(&batch_two),
        [(event.reason.clone(), "They actually disagree".to_owned())]
    );

    // The same key is a duplicate, a relation to itself is refused, a stale
    // version conflicts.
    assert_eq!(
        commands
            .relate(
                plain(member, 0x8A1D2, &none),
                (end(1, 1, 1), end(1, 1, 1)),
                RelationTypeWire::RelatedTo,
                ""
            )
            .await
            .map(|receipt| receipt.relation),
        Err(WorkbenchError::Invalid(SELF_RELATION))
    );
    assert_eq!(
        commands
            .correct_relation(
                plain(owner, 0x8A1D3, &none),
                (1, 1),
                ends,
                RelationTypeWire::RelatedTo,
                ("", "Stale")
            )
            .await
            .map(|receipt| receipt.relation),
        Err(WorkbenchError::Conflict)
    );
    // The reverse direction and another type are other relations: a cycle.
    let reverse = commands
        .relate(
            plain(member, 0x8A1D4, &none),
            (ends.1, ends.0),
            RelationTypeWire::Disputes,
            "",
        )
        .await
        .expect("concept relations: reverse");
    assert_eq!(reverse.relation, 2);
    assert_eq!(
        commands
            .relate(
                plain(owner, 0x8A1D5, &none),
                (ends.1, ends.0),
                RelationTypeWire::Disputes,
                "Another condition"
            )
            .await
            .map(|receipt| receipt.relation),
        Err(WorkbenchError::Invalid(DUPLICATE_RELATION))
    );
    // Retract relation 2 at version 1, then the key is free again.
    let retracted = commands
        .retract_relation(plain(owner, 0x8A1D6, &none), (2, 1), "Not a real relation")
        .await
        .expect("concept relations: retract");
    assert_eq!((retracted.relation, retracted.version), (2, 1));
    let batch_three = observed.last();
    assert!(batch_three.topic_guard.is_none());
    assert_eq!(declarations(&batch_three), [(TOPIC, 3), (stream, 6)].into());
    assert_eq!(
        batch_three.idempotency.request_digest,
        retract_relation_digest((2, 1), "Not a real relation")
    );
    let DomainEvent::Concept(ConceptEvent::RelationRetracted(event)) = &batch_three.events[0].event
    else {
        panic!("concept relations: a relation retraction");
    };
    assert_eq!(
        event,
        &RelationRetracted {
            topic_id: TOPIC,
            topic_version: 3,
            relation: 2,
            previous_version: 1,
            reason: event.reason.clone(),
            author: owner,
        }
    );
    for attempt in [
        commands
            .correct_relation(
                plain(owner, 0x8A1D7, &none),
                (2, 1),
                (ends.1, ends.0),
                RelationTypeWire::RelatedTo,
                ("", "Again"),
            )
            .await
            .map(|receipt| receipt.relation),
        commands
            .retract_relation(plain(owner, 0x8A1D8, &none), (2, 1), "Again")
            .await
            .map(|receipt| receipt.relation),
    ] {
        assert_eq!(attempt, Err(WorkbenchError::Invalid(RETRACTED)));
    }
    let again = commands
        .relate(
            plain(member, 0x8A1D9, &none),
            (ends.1, ends.0),
            RelationTypeWire::Disputes,
            "",
        )
        .await
        .expect("concept relations: recorded again");
    assert_eq!(
        again.relation, 3,
        "a retracted key is recreated as a new relation"
    );

    Facts {
        ends,
        sourced,
        recorded,
        corrected,
        retracted,
        owner_target_snapshot: 0,
    }
}

async fn links_phase(env: Env<'_>) {
    let Env {
        p,
        commands,
        observed,
        owner,
        member,
    } = env;
    let stream = concept_stream_id(TOPIC);
    let relay = client_relay_stream_id(TOPIC);
    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let none = Choice::none();
    // ── links ──────────────────────────────────────────────────────────────
    let read = commands.read(owner, TOPIC).await.unwrap();
    assert_eq!(read.target_candidates.len(), 5);
    let mut linked = Vec::new();
    for (index, (kind, text)) in [
        (LinkTargetKindWire::Claim, Some(CLAIM_A_BODY)),
        (LinkTargetKindWire::Decision, None),
        (LinkTargetKindWire::Official, None),
        (LinkTargetKindWire::Statement, None),
    ]
    .into_iter()
    .enumerate()
    {
        let read = commands.read(owner, TOPIC).await.unwrap();
        let target = target_of(&read, kind, text);
        let before_stream = match kind {
            LinkTargetKindWire::Claim => CLAIM_A,
            LinkTargetKindWire::Decision => decision,
            LinkTargetKindWire::Official => official,
            LinkTargetKindWire::Statement => relay,
        };
        let judged_version = p.reader.load_events(before_stream).await.unwrap().len() as u64;
        let head = commands.head().await;
        let command = 0x8A1E0 + index as u128;
        // The first link also cites a statement and the public material.
        let link_choice = if index == 0 {
            let public = read
                .material_candidates
                .iter()
                .find(|candidate| candidate.title == PUBLIC_TITLE)
                .expect("concept relations: public candidate")
                .handle;
            Choice {
                snapshot: read.candidate_snapshot,
                sources: vec![statement(1, 1), material(public, 1)],
            }
        } else {
            none.clone()
        };
        let receipt = commands
            .link(
                plain(owner, command, &link_choice),
                end(1, 1, 1),
                target,
                if index == 0 { CONDITION } else { "" },
            )
            .await
            .expect("concept relations: link");
        assert_eq!(receipt.version, 1);
        let batch_link = observed.last();
        let declared = declarations(&batch_link);
        assert_eq!(
            declared.get(&before_stream),
            Some(&judged_version),
            "{kind:?}"
        );
        assert_eq!(declared.get(&TOPIC), Some(&3));
        assert!(declared.contains_key(&stream));
        let guard = batch_link
            .topic_guard
            .as_ref()
            .expect("concept relations: a target-choosing link holds the guard");
        assert_eq!(guard.snapshot_position, head);
        assert!(matches!(guard.scope, TopicSnapshotGuardScope::All));
        assert_eq!(
            batch_link.idempotency.key,
            key(owner, "RecordLink", command)
        );
        assert_eq!(
            batch_link.idempotency.request_digest,
            record_link_digest(
                end(1, 1, 1),
                target,
                (index == 0).then_some(CONDITION),
                &link_choice
            ),
            "{kind:?}"
        );
        let DomainEvent::Concept(ConceptEvent::MeaningLinkRecorded(event)) =
            &batch_link.events[0].event
        else {
            panic!("concept relations: a link event");
        };
        assert!(!event.link_id.is_nil());
        assert_eq!(event.meaning, domain_end(end(1, 1, 1)));
        assert_eq!(batch_link.events[0].header.stream_id, stream);
        assert_eq!(workbench_topic_of(&batch_link.events[0].event), Some(TOPIC));
        linked.push(event.clone());
    }
    let expected_targets = [
        LinkTarget::Claim {
            claim_id: CLAIM_A,
            version: 1,
        },
        LinkTarget::Decision { wording_version: 1 },
        LinkTarget::Official {
            official_version: 1,
            wording_version: 1,
            topic_version: 3,
        },
        LinkTarget::Statement {
            statement: 1,
            version: 1,
        },
    ];
    for (event, target) in linked.iter().zip(expected_targets) {
        assert_eq!(event.target, target);
    }
    assert_eq!(
        linked
            .iter()
            .map(|event: &MeaningLinkRecorded| event.link_id)
            .collect::<BTreeSet<_>>()
            .len(),
        4,
        "concept relations: each link has its own internal id"
    );
    // The link wrote nothing to the claim, decision, official or relay
    // streams.
    for (stream_id, count) in [(CLAIM_A, 1), (decision, 1), (official, 1), (relay, 1)] {
        assert_eq!(
            p.reader.load_events(stream_id).await.unwrap().len(),
            count,
            "concept relations: a link never writes {stream_id}"
        );
    }
    // Duplicate, unavailable target, and stale target set.
    let read = commands.read(member, TOPIC).await.unwrap();
    let again_claim = target_of(&read, LinkTargetKindWire::Claim, Some(CLAIM_A_BODY));
    assert_eq!(
        commands
            .link(plain(member, 0x8A1E8, &none), end(1, 1, 1), again_claim, "")
            .await
            .map(|receipt| receipt.version),
        Err(WorkbenchError::Invalid(DUPLICATE_LINK))
    );
    assert_eq!(
        commands
            .link(
                plain(member, 0x8A1E9, &none),
                end(2, 2, 1),
                (
                    LinkTargetChoiceWire {
                        kind: LinkTargetKindWire::Statement,
                        handle: 9,
                        version: 1
                    },
                    read.target_snapshot
                ),
                ""
            )
            .await
            .map(|receipt| receipt.version),
        Err(WorkbenchError::Invalid(TARGET_UNAVAILABLE))
    );
    assert_eq!(
        commands
            .link(
                plain(member, 0x8A1EA, &none),
                end(2, 2, 1),
                (again_claim.0, read.target_snapshot.wrapping_add(1)),
                ""
            )
            .await
            .map(|receipt| receipt.version),
        Err(WorkbenchError::Conflict)
    );

    // A member corrects link 1 (claim A) to claim B with a reason; another
    // retracts it.
    let read = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(read.links.len(), 4);
    let claim_b = target_of(&read, LinkTargetKindWire::Claim, Some(CLAIM_B_BODY));
    let corrected_link = commands
        .correct_link(
            plain(member, 0x8A1EB, &none),
            (1, read.link_snapshot, 1),
            end(1, 1, 1),
            claim_b,
            "Wrong claim",
        )
        .await
        .expect("concept relations: correct link");
    assert_eq!(corrected_link.version, 2);
    let batch_corrected = observed.last();
    assert_eq!(
        batch_corrected.idempotency.request_digest,
        correct_link_digest(
            (1, read.link_snapshot, 1),
            end(1, 1, 1),
            claim_b,
            (None, "Wrong claim"),
            &none
        )
    );
    assert!(matches!(
        batch_corrected
            .topic_guard
            .as_ref()
            .map(|guard| &guard.scope),
        Some(TopicSnapshotGuardScope::All)
    ));
    assert_eq!(declarations(&batch_corrected).get(&CLAIM_B), Some(&1));
    let DomainEvent::Concept(ConceptEvent::MeaningLinkCorrected(event)) =
        &batch_corrected.events[0].event
    else {
        panic!("concept relations: a link correction");
    };
    assert_eq!(
        event,
        &MeaningLinkCorrected {
            topic_id: TOPIC,
            topic_version: 3,
            link_id: linked[0].link_id,
            previous_version: 1,
            version: 2,
            meaning: domain_end(end(1, 1, 1)),
            target: LinkTarget::Claim {
                claim_id: CLAIM_B,
                version: 1
            },
            condition: None,
            reason: event.reason.clone(),
            author: member,
            sources: Vec::new(),
        }
    );
    let read = commands.read(owner, TOPIC).await.unwrap();
    let retracted_link = commands
        .retract_link(
            plain(owner, 0x8A1EC, &none),
            (1, read.link_snapshot, 2),
            "No longer relevant",
        )
        .await
        .expect("concept relations: retract link");
    assert_eq!(retracted_link.version, 2);
    let batch_retracted = observed.last();
    assert!(batch_retracted.topic_guard.is_none());
    assert_eq!(
        declarations(&batch_retracted)
            .keys()
            .copied()
            .collect::<BTreeSet<_>>(),
        [TOPIC, stream].into()
    );
    assert_eq!(
        batch_retracted.idempotency.request_digest,
        retract_link_digest((1, read.link_snapshot, 2), "No longer relevant")
    );
    let DomainEvent::Concept(ConceptEvent::MeaningLinkRetracted(event)) =
        &batch_retracted.events[0].event
    else {
        panic!("concept relations: a link retraction");
    };
    assert_eq!(
        event,
        &MeaningLinkRetracted {
            topic_id: TOPIC,
            topic_version: 3,
            link_id: linked[0].link_id,
            previous_version: 2,
            reason: event.reason.clone(),
            author: owner,
        }
    );
    let read = commands.read(owner, TOPIC).await.unwrap();
    assert_eq!(
        commands
            .retract_link(
                plain(owner, 0x8A1ED, &none),
                (1, read.link_snapshot, 2),
                "Again"
            )
            .await
            .map(|receipt| receipt.version),
        Err(WorkbenchError::Invalid(RETRACTED))
    );
    assert_eq!(
        commands
            .retract_link(
                plain(owner, 0x8A1EE, &none),
                (9, read.link_snapshot, 1),
                "Ghost"
            )
            .await
            .map(|receipt| receipt.version),
        Err(WorkbenchError::Invalid(NO_RELATION))
    );
}

async fn replay_phase(env: Env<'_>, facts: &Facts) {
    let Env {
        p: _,
        commands,
        observed,
        owner,
        member,
    } = env;
    let none = Choice::none();
    let ends = facts.ends;
    let sourced = facts.sourced.clone();
    let recorded = facts.recorded.clone();
    let corrected = facts.corrected.clone();
    let retracted = facts.retracted.clone();
    // ── replay: authorized first, then the original receipt ────────────────
    let batches = observed.count();
    assert_eq!(
        commands
            .relate(
                plain(owner, 0x8A1D0, &sourced),
                ends,
                RelationTypeWire::DependsOn,
                CONDITION
            )
            .await
            .expect("concept relations: relation replay"),
        recorded
    );
    assert_eq!(
        commands
            .correct_relation(
                plain(member, 0x8A1D1, &none),
                (1, 1),
                ends,
                RelationTypeWire::Disputes,
                ("", "They actually disagree")
            )
            .await
            .expect("concept relations: correction replay"),
        corrected
    );
    assert_eq!(
        commands
            .retract_relation(plain(owner, 0x8A1D6, &none), (2, 1), "Not a real relation")
            .await
            .expect("concept relations: retraction replay"),
        retracted
    );
    assert_eq!(
        commands
            .relate(
                plain(owner, 0x8A1D0, &sourced),
                ends,
                RelationTypeWire::DependsOn,
                "A different condition"
            )
            .await
            .map(|receipt| receipt.relation),
        Err(WorkbenchError::Conflict),
        "concept relations: another digest conflicts"
    );
    assert_eq!(
        commands
            .relate(
                plain(OUTSIDER, 0x8A1F0, &none),
                ends,
                RelationTypeWire::RelatedTo,
                ""
            )
            .await
            .map(|receipt| receipt.relation),
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        observed.count(),
        batches,
        "concept relations: no commit attempted"
    );
}

async fn viewers_phase(env: Env<'_>, facts: &mut Facts) {
    let Env {
        p: _,
        commands,
        observed: _,
        owner,
        member,
    } = env;
    // ── what each viewer reads ─────────────────────────────────────────────
    let owner_read = commands.read(owner, TOPIC).await.unwrap();
    let member_read = commands.read(member, TOPIC).await.unwrap();
    assert_eq!(owner_read.relations.len(), 3);
    let first = relation_row(&owner_read, 1);
    assert_eq!(first.recorded_by, OWNER_HANDLE);
    assert_eq!(first.current.version, 2);
    assert_eq!(first.current.recorded_by, MEMBER_HANDLE);
    assert_eq!(first.current.relation_type, RelationTypeWire::Disputes);
    assert_eq!(
        first.current.reason.as_deref(),
        Some("They actually disagree")
    );
    assert_eq!(first.previous.len(), 1);
    assert_eq!(first.previous[0].condition.as_deref(), Some(CONDITION));
    assert_eq!(
        first.previous[0]
            .sources
            .iter()
            .filter_map(|source| source.title.clone())
            .collect::<Vec<_>>(),
        [PUBLIC_TITLE.to_owned(), PRIVATE_TITLE.to_owned()],
        "concept relations: the owner reads her own private source"
    );
    let second = relation_row(&owner_read, 2);
    assert!(second.retracted.is_some());
    assert_eq!(
        second
            .retracted
            .as_ref()
            .map(|closed| closed.reason.as_str()),
        Some("Not a real relation")
    );
    // The member reads the same rows without the private source.
    let member_first = relation_row(&member_read, 1);
    assert_eq!(
        member_first.previous[0]
            .sources
            .iter()
            .filter_map(|source| source.title.clone())
            .collect::<Vec<_>>(),
        [PUBLIC_TITLE.to_owned()]
    );
    let member_json = serde_json::to_string(&member_read).unwrap();
    for secret in [PRIVATE_TITLE, "Private body"] {
        assert!(!member_json.contains(secret), "concept relations: {secret}");
    }
    assert!(!contains_uuid(&member_json));
    assert!(!contains_uuid(&serde_json::to_string(&owner_read).unwrap()));
    assert_eq!(owner_read.links.len(), 4);
    assert_eq!(
        owner_read
            .links
            .iter()
            .map(|row| row.link)
            .collect::<Vec<_>>(),
        [1, 2, 3, 4]
    );
    assert_eq!(
        owner_read.links[0].retracted.as_ref().map(|r| r.version),
        Some(2)
    );
    assert_eq!(
        owner_read.links[0].current.target.text.as_deref(),
        Some(CLAIM_B_BODY)
    );
    assert_eq!(
        owner_read.links[0].previous[0].target.text.as_deref(),
        Some(CLAIM_A_BODY)
    );
    assert_eq!(
        owner_read.links[0].previous[0]
            .target
            .epistemic_state
            .as_deref(),
        Some("Conditional assumption")
    );
    assert_eq!(
        owner_read.links[0].previous[0].target.condition.as_deref(),
        Some("Only for paying customers")
    );
    assert_eq!(
        owner_read.links[1].current.target.text.as_deref(),
        Some(WORDING)
    );
    assert_eq!(
        owner_read.links[1].current.target.uncertainty.as_deref(),
        Some("Staffing is unknown")
    );
    assert_eq!(
        owner_read.links[2].current.target.standing.as_deref(),
        Some("Current")
    );
    assert_eq!(owner_read.link_snapshot, member_read.link_snapshot);
    assert_eq!(owner_read.target_snapshot, member_read.target_snapshot);
    facts.owner_target_snapshot = owner_read.target_snapshot;
}

async fn moves_phase(env: Env<'_>, facts: &Facts) {
    let Env {
        p,
        commands,
        observed: _,
        owner,
        member: _,
    } = env;
    // ── the target moves: recorded version kept, `changed` shown ───────────
    review_claim(p, owner, 0x8A1A0, CLAIM_A, 1).await;
    // Link 1 now points at claim B; claim A moved (it is no longer chosen).
    let read = commands.read(owner, TOPIC).await.unwrap();
    assert_ne!(read.target_snapshot, facts.owner_target_snapshot);
    let moved = target_of(&read, LinkTargetKindWire::Claim, Some(CLAIM_A_BODY));
    assert_eq!(moved.0.version, 2);
}

async fn competition_phase(env: Env<'_>) {
    let Env {
        p,
        commands,
        observed,
        owner,
        member,
    } = env;
    let read = commands.read(owner, TOPIC).await.unwrap();
    let none = Choice::none();
    // ── competition: judged on a snapshot before a competing write ─────────
    let pinned = commands.snapshot().await;
    let stale_choice = target_of(&read, LinkTargetKindWire::Claim, Some(CLAIM_B_BODY));
    review_claim(p, owner, 0x8A1A1, CLAIM_B, 1).await;
    let before = replay(p, "concept relations: review conflict").await;
    assert_eq!(
        commands
            .link(
                pinned_by(&pinned, member, 0x8A1F1, &none),
                end(2, 2, 1),
                stale_choice,
                ""
            )
            .await
            .map(|receipt| receipt.version),
        Err(WorkbenchError::Conflict),
        "concept relations: a reviewed claim conflicts the link"
    );
    let failed = observed.last();
    assert!(matches!(
        failed.topic_guard.as_ref().map(|guard| &guard.scope),
        Some(TopicSnapshotGuardScope::All)
    ));
    assert_eq!(
        replay(p, "concept relations: review conflict").await.events,
        before.events
    );
    for write in &failed.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }
    assert!(p
        .commit
        .lookup_idempotent(&failed.idempotency.key, failed.idempotency.request_digest)
        .await
        .unwrap()
        .is_none());
    // A new claim after the judged snapshot is a new candidate: only the
    // topic-wide guard sees it.
    let pinned = commands.snapshot().await;
    let read = commands.read(member, TOPIC).await.unwrap();
    let chosen = target_of(&read, LinkTargetKindWire::Decision, None);
    compete_with_claim(p, owner, 0x8A1B0).await;
    assert_eq!(
        commands
            .link(
                pinned_by(&pinned, member, 0x8A1F2, &none),
                end(2, 2, 1),
                chosen,
                ""
            )
            .await
            .map(|receipt| receipt.version),
        Err(WorkbenchError::Conflict),
        "concept relations: a new candidate conflicts the link"
    );
    // A retraction chooses nothing: unrelated activity never conflicts it.
    let pinned = commands.snapshot().await;
    let read = commands.read(member, TOPIC).await.unwrap();
    let live = read
        .links
        .iter()
        .find(|row| row.retracted.is_none())
        .expect("concept relations: a live link");
    compete_with_material(p, owner, 0x8A1B8).await;
    let closed = commands
        .retract_link(
            pinned_by(&pinned, member, 0x8A1F3, &none),
            (live.link, read.link_snapshot, live.current.version),
            "Closed after unrelated activity",
        )
        .await
        .expect("concept relations: a retraction ignores unrelated writes");
    assert_eq!(closed.version, 1);
    assert!(observed.last().topic_guard.is_none());
}

async fn concept_stream_phase(env: Env<'_>) {
    let Env {
        p,
        commands,
        observed,
        owner,
        member,
    } = env;
    let none = Choice::none();
    // ── a competing concept-stream write conflicts, the same command then
    //    records on fresh facts ────────────────────────────────────────────
    let pinned = commands.snapshot().await;
    commands
        .add(None, owner, 0x8A1F4, (2, "Another order meaning"), &none)
        .await
        .expect("concept relations: competing meaning");
    let before = replay(p, "concept relations: concept conflict").await;
    assert_eq!(
        commands
            .relate(
                pinned_by(&pinned, member, 0x8A1F5, &none),
                (end(1, 3, 1), end(2, 2, 1)),
                RelationTypeWire::RelatedTo,
                ""
            )
            .await
            .map(|receipt| receipt.relation),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(
        replay(p, "concept relations: concept conflict")
            .await
            .events,
        before.events
    );
    let retried = commands
        .relate(
            plain(member, 0x8A1F5, &none),
            (end(1, 3, 1), end(2, 2, 1)),
            RelationTypeWire::RelatedTo,
            "",
        )
        .await
        .expect("concept relations: retried relation");
    assert_eq!(retried.relation, 4);
}

async fn isolation_phase(env: Env<'_>) {
    let Env {
        p,
        commands,
        observed: _,
        owner,
        member,
    } = env;
    // ── isolation ──────────────────────────────────────────────────────────
    let other = commands.read(owner, OTHER_TOPIC).await.unwrap();
    assert!(other.relations.is_empty() && other.links.is_empty());
    assert!(other.target_candidates.is_empty());
    assert_eq!(
        commands
            .read(member, OTHER_TOPIC)
            .await
            .map(|read| read.relations.len()),
        Err(WorkbenchError::NotFound)
    );
    replay(p, "concept relations: gap free")
        .await
        .validate_gap_free()
        .unwrap();

    // ── the owner's private source is withdrawn: nobody reads it ───────────
    let mut withdrawal = batch(owner, 0x8A1B9, &[(PRIVATE, 1, 1)]);
    withdrawal.content_writes = vec![ContentWrite {
        reference: reference(0x90),
        body: "Not usable".into(),
    }];
    officialization_events(
        &mut withdrawal,
        vec![DomainEvent::MaterialWithdrawn(crate::MaterialWithdrawn {
            schema_version: 1,
            material_id: PRIVATE,
            topic_id: TOPIC,
            withdrawn_by: owner,
            reason: reference(0x90),
        })],
    );
    p.commit
        .commit(withdrawal)
        .await
        .expect("concept relations: withdrawal");
    let owner_after = commands.read(owner, TOPIC).await.unwrap();
    assert!(!serde_json::to_string(&owner_after)
        .unwrap()
        .contains(PRIVATE_TITLE));
    assert_eq!(
        relation_row(&owner_after, 1).previous[0].sources.len(),
        2,
        "concept relations: the statement and the public material remain"
    );
}

/// A member removed after the judged snapshot cannot commit, and the removed
/// member's earlier command is refused before any replay.
async fn membership_phase(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    clock: &Arc<FakeClock>,
) {
    let none = Choice::none();
    let ends = (end(1, 1, 1), end(2, 2, 1));
    let p = h.fresh().await;
    seed_relations(&p, owner, member).await;
    let ids = FakeId::new(0x8A700, 0x8A700);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock,
        owner,
        member,
    };
    commands
        .create(None, owner, 0x8A2A0, ("Account", "A billing entity"), &none)
        .await
        .expect("concept relations: membership fixture");
    commands
        .create(None, member, 0x8A2A1, ("Order", "A purchase"), &none)
        .await
        .expect("concept relations: membership fixture");
    let kept = commands
        .relate(
            plain(member, 0x8A2A2, &none),
            ends,
            RelationTypeWire::RelatedTo,
            "",
        )
        .await
        .expect("concept relations: kept");
    assert_eq!(kept.relation, 1);
    let pinned = commands.snapshot().await;
    let mut removal = batch(owner, 0x8A2B0, &[(TOPIC, 3, 1)]);
    removal.content_writes.clear();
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
        .expect("concept relations: competing removal");
    assert_eq!(
        commands
            .retract_relation(pinned_by(&pinned, member, 0x8A2A3, &none), (1, 1), "Late")
            .await
            .map(|receipt| receipt.relation),
        Err(WorkbenchError::Conflict)
    );
    let batches = observed.count();
    assert_eq!(
        commands
            .relate(
                plain(member, 0x8A2A2, &none),
                ends,
                RelationTypeWire::RelatedTo,
                ""
            )
            .await
            .map(|receipt| receipt.relation),
        Err(WorkbenchError::NotFound),
        "concept relations: a removed member's retry is not replayed"
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        commands.read(owner, TOPIC).await.unwrap().relations[0].recorded_by,
        "a former member"
    );
}

/// Every fault rolls back each of the six commands whole.
async fn rollback_phase(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    clock: &Arc<FakeClock>,
) {
    let stream = concept_stream_id(TOPIC);
    let none = Choice::none();
    let ends = (end(1, 1, 1), end(2, 2, 1));
    // ── every fault rolls back each of the six commands whole ──────────────
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed_relations(&p, owner, member).await;
        let ids = FakeId::new(0x8A800, 0x8A800);
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let capturing = Commands {
            p: &p,
            commit: &capture,
            ids: &ids,
            clock,
            owner,
            member,
        };
        let real = ObservedCommit::new(p.commit.clone(), false);
        let committing = Commands {
            p: &p,
            commit: &real,
            ids: &ids,
            clock,
            owner,
            member,
        };
        committing
            .create(None, owner, 0x8A3A0, ("Account", "A billing entity"), &none)
            .await
            .expect("concept relations: rollback fixture");
        committing
            .create(None, member, 0x8A3A1, ("Order", "A purchase"), &none)
            .await
            .expect("concept relations: rollback fixture");
        // Record relation: the condition body, one event, no sources.
        assert_eq!(
            capturing
                .relate(
                    plain(owner, 0x8A3B0, &none),
                    ends,
                    RelationTypeWire::DependsOn,
                    CONDITION
                )
                .await
                .map(|receipt| receipt.relation),
            Err(WorkbenchError::Unavailable)
        );
        let first = capture.last();
        assert_eq!((first.events.len(), first.content_writes.len()), (1, 1));
        rolled_back(h, &p, &first, stage).await;
        assert_eq!(
            capturing
                .correct_relation(
                    plain(member, 0x8A3B1, &none),
                    (1, 1),
                    ends,
                    RelationTypeWire::Disputes,
                    (CONDITION, "Changed")
                )
                .await
                .map(|receipt| receipt.relation),
            Err(WorkbenchError::Unavailable)
        );
        let second = capture.last();
        assert_eq!((second.events.len(), second.content_writes.len()), (1, 2));
        rolled_back(h, &p, &second, stage).await;
        assert_eq!(
            capturing
                .retract_relation(plain(owner, 0x8A3B2, &none), (1, 2), "Closed")
                .await
                .map(|receipt| receipt.relation),
            Err(WorkbenchError::Unavailable)
        );
        let third = capture.last();
        assert_eq!((third.events.len(), third.content_writes.len()), (1, 1));
        assert!(third.topic_guard.is_none());
        rolled_back(h, &p, &third, stage).await;
        // Links: the decision as the target (every fixture has it).
        let read = capturing.read(owner, TOPIC).await.unwrap();
        let decision_target = target_of(&read, LinkTargetKindWire::Decision, None);
        assert_eq!(
            capturing
                .link(
                    plain(owner, 0x8A3B3, &none),
                    end(1, 1, 1),
                    decision_target,
                    CONDITION
                )
                .await
                .map(|receipt| receipt.version),
            Err(WorkbenchError::Unavailable)
        );
        let fourth = capture.last();
        assert_eq!((fourth.events.len(), fourth.content_writes.len()), (1, 1));
        assert!(fourth.topic_guard.is_some());
        rolled_back(h, &p, &fourth, stage).await;
        let read = capturing.read(owner, TOPIC).await.unwrap();
        let claim_target = target_of(&read, LinkTargetKindWire::Claim, Some(CLAIM_B_BODY));
        assert_eq!(
            capturing
                .correct_link(
                    plain(member, 0x8A3B4, &none),
                    (1, read.link_snapshot, 1),
                    end(1, 1, 1),
                    claim_target,
                    "Other target"
                )
                .await
                .map(|receipt| receipt.version),
            Err(WorkbenchError::Unavailable)
        );
        let fifth = capture.last();
        assert_eq!((fifth.events.len(), fifth.content_writes.len()), (1, 1));
        rolled_back(h, &p, &fifth, stage).await;
        let read = capturing.read(owner, TOPIC).await.unwrap();
        assert_eq!(
            capturing
                .retract_link(
                    plain(owner, 0x8A3B5, &none),
                    (1, read.link_snapshot, 2),
                    "Closed"
                )
                .await
                .map(|receipt| receipt.version),
            Err(WorkbenchError::Unavailable)
        );
        let sixth = capture.last();
        assert_eq!((sixth.events.len(), sixth.content_writes.len()), (1, 1));
        assert!(sixth.topic_guard.is_none());
        rolled_back(h, &p, &sixth, stage).await;
        assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 8);
        replay(&p, "concept relations: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
}
