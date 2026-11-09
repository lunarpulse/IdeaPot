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
use ideapot_wire::{
    ConceptMaterialCandidateWire, ConceptSourceChoiceWire, ConceptSourceKindWire,
    ConceptSourceWire, ConceptStatementCandidateWire, ConceptWire, ConceptsWire,
    MeaningVersionWire, MeaningWire,
};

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
const SOURCE_UNAVAILABLE: &str = "The selected source is unavailable.";
const NO_TARGET: &str = "That concept or meaning is not in this topic.";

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
        Err(WorkbenchError::Invalid(NO_TARGET.into()))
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
            Err(WorkbenchError::Invalid(SOURCE_UNAVAILABLE.into())),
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
        Err(WorkbenchError::Invalid(SOURCE_UNAVAILABLE.into()))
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
        Err(WorkbenchError::Invalid(SOURCE_UNAVAILABLE.into()))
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
        })],
    );
    p.commit
        .commit(batch)
        .await
        .expect("concept: second competing material");
}
