// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-06 concepts and meanings (epic 7 entry 5) against the in-memory ledger:
//! any current topic member creates a concept with its first meaning, adds an
//! independent meaning under a concept they choose and corrects any meaning
//! with a reason, each in one atomic batch (bodies, one event on the topic's
//! concept stream, receipt). The raw text is validated before any port call;
//! replays come only after the current-member check; stale versions, changed
//! candidate sets and anything that changed the topic after a source-choosing
//! judgement conflict; a private source is never shown to, counted for or
//! numbered for anyone but its owner.

use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use std::{
    collections::BTreeSet,
    future::Future,
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

use async_trait::async_trait;
use ideapot_application::{
    add_meaning, concept_stream_id, correct_meaning, create_concept, handle_membership,
    handle_open_topic, handle_share_items, handle_workbench, record_client_opinion,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        conformance::persistence::CommitStage,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        inspection::contains_uuid as has_uuid,
    },
    AccessReadPort, Actor, ActorKind, AddMeaningRequest, ClientChannel, ClockPort,
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, ConceptEvent, ConceptReceipt,
    ConceptService, ConceptSource, ContentRef, ContentStorePort, CorrectMeaningRequest,
    CreateConceptRequest, DomainEvent, IdempotencyKey, MembershipAction, MembershipRequest,
    OpenTopicRequest, PortError, Principal, RecordClientOpinionRequest, RecordedDomainEvent,
    SharingService, TopicAccessSnapshot, TopicCommandPorts, TopicSnapshotGuardScope, Uuid,
    WorkbenchCommandPorts, WorkbenchError, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_wire::{
    sharing::{ShareItemsWire, ShareSelectionWire, SharingPreviewRequestWire},
    ConceptSourceChoiceWire, ConceptSourceKindWire, ConceptsWire, WorkbenchActionWire,
    WorkbenchCommandWire,
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
/// Member `zara`.
const A: u128 = 2;
/// Member `mina`.
const B: u128 = 3;
const OUTSIDER: u128 = 99;
const MEMBERS: [u128; 3] = [OWNER, A, B];

/// 2023-11-14T22:13:20Z.
const NOW_MS: i64 = 1_700_000_000_000;
const YESTERDAY: i64 = 1_699_833_600_000_000;
const NOT_PERSON: MessageCodeWire = MessageCodeWire::PersonRequired;
const SOURCE_UNAVAILABLE: MessageCodeWire = MessageCodeWire::SourceUnavailable;
const NO_TARGET: MessageCodeWire = MessageCodeWire::ConceptNotInTopic;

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
        _ => "ghost",
    }
}

fn json<T: serde::Serialize>(value: &T) -> String {
    serde_json::to_string(value).unwrap()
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
            .hidden
            .lock()
            .contains(&(reference.content_id, reference.version))
        {
            return Ok(None);
        }
        self.store.get(reference).await
    }
}

/// Owner `owner`, members `zara` (A) and `mina` (B), the topic's Topic
/// members material "Pilot log" (owner) and one client statement (owner).
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    topic: Uuid,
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
            commands: AtomicU64::new(0),
        };
        f.topic = f.open("Glossary").await;
        for member in [A, B] {
            f.member(member, MembershipAction::Admit).await;
        }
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
                purpose: "Agree what the words mean".into(),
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

    async fn workbench(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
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
        .target_id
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
    }

    async fn revise(&self, who: u128, material: Uuid, version: u64) {
        self.workbench(
            who,
            WorkbenchActionWire::ReviseMaterial {
                material_id: material,
                version,
                filename: "notes.md".into(),
                body: "Revised body".into(),
                reason: "Corrected".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await;
    }

    async fn withdraw(&self, who: u128, material: Uuid) {
        self.workbench(
            who,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: material,
                reason: "Not usable".into(),
            },
        )
        .await;
    }

    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    fn service(&self) -> ConceptService {
        ConceptService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
    }

    /// A client statement the team may cite; returns its number.
    async fn statement(&self, who: u128) -> u64 {
        record_client_opinion(
            &self.ports(),
            &human(who),
            RecordClientOpinionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                quote: "Accounts are billing entities".into(),
                speaker: "Ms. Han".into(),
                channel: ClientChannel::Email,
                source_time_micros: YESTERDAY,
                changes: Vec::new(),
            },
        )
        .await
        .expect("client statement")
        .statement
    }

    async fn read(&self, viewer: u128) -> ConceptsWire {
        self.read_result(viewer).await.expect("concept read")
    }

    async fn read_result(&self, viewer: u128) -> Result<ConceptsWire, WorkbenchError> {
        self.service()
            .read_reflected(id(viewer), self.topic)
            .await
            .map(|(mut read, _)| {
                read.read_at_micros = 0;
                read
            })
    }

    fn create_request(&self, term: &str, text: &str) -> CreateConceptRequest {
        CreateConceptRequest {
            topic_id: self.topic,
            command_id: self.command(),
            term: term.into(),
            text: text.into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        }
    }

    fn add_request(&self, concept: u64, text: &str) -> AddMeaningRequest {
        AddMeaningRequest {
            topic_id: self.topic,
            command_id: self.command(),
            concept,
            text: text.into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        }
    }

    fn correct_request(
        &self,
        concept: u64,
        meaning: u64,
        version: u64,
        text: &str,
        reason: &str,
    ) -> CorrectMeaningRequest {
        CorrectMeaningRequest {
            topic_id: self.topic,
            command_id: self.command(),
            concept,
            meaning,
            version,
            text: text.into(),
            reason: reason.into(),
            candidate_snapshot: 0,
            sources: Vec::new(),
        }
    }

    async fn create(&self, who: u128, term: &str, text: &str) -> ConceptReceipt {
        create_concept(&self.ports(), &human(who), self.create_request(term, text))
            .await
            .expect("concept created")
    }

    async fn add(&self, who: u128, concept: u64, text: &str) -> ConceptReceipt {
        add_meaning(&self.ports(), &human(who), self.add_request(concept, text))
            .await
            .expect("meaning added")
    }

    async fn correct(
        &self,
        who: u128,
        (concept, meaning, version): (u64, u64, u64),
        text: &str,
        reason: &str,
    ) -> ConceptReceipt {
        correct_meaning(
            &self.ports(),
            &human(who),
            self.correct_request(concept, meaning, version, text, reason),
        )
        .await
        .expect("meaning corrected")
    }

    fn concept_events(&self) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| matches!(recorded.event, DomainEvent::Concept(_)))
            .collect()
    }

    /// Everything a concept command stored: every concept event as JSON and as
    /// canonical bytes, and the body behind every content reference those
    /// events hold (term, meaning, reason). This is where a leak of a private
    /// source's title or body would have to show up.
    fn concept_stored(&self) -> String {
        let mut text = String::new();
        for recorded in self.store.events() {
            let DomainEvent::Concept(event) = &recorded.event else {
                continue;
            };
            text.push_str(&json(event));
            text.push_str(&String::from_utf8_lossy(recorded.header.payload.as_bytes()));
            let refs: Vec<&ContentRef> = match event {
                ConceptEvent::ConceptCreated(created) => vec![&created.term, &created.text],
                ConceptEvent::MeaningAdded(added) => vec![&added.text],
                ConceptEvent::MeaningCorrected(corrected) => {
                    vec![&corrected.text, &corrected.reason]
                }
                ConceptEvent::RelationRecorded(recorded) => recorded.condition.iter().collect(),
                ConceptEvent::RelationCorrected(corrected) => corrected
                    .condition
                    .iter()
                    .chain(std::iter::once(&corrected.reason))
                    .collect(),
                ConceptEvent::RelationRetracted(retracted) => vec![&retracted.reason],
                ConceptEvent::MeaningLinkRecorded(recorded) => recorded.condition.iter().collect(),
                ConceptEvent::MeaningLinkCorrected(corrected) => corrected
                    .condition
                    .iter()
                    .chain(std::iter::once(&corrected.reason))
                    .collect(),
                ConceptEvent::MeaningLinkRetracted(retracted) => vec![&retracted.reason],
            };
            for reference in refs {
                text.push_str(&self.store.content(reference).expect("a stored body"));
            }
        }
        text
    }
}

fn event_of(recorded: &RecordedDomainEvent) -> &ConceptEvent {
    match &recorded.event {
        DomainEvent::Concept(event) => event,
        other => panic!("not a concept event: {other:?}"),
    }
}

#[path = "concept/correction.rs"]
mod correction;
#[path = "concept/relations.rs"]
mod relations;

// ── independent meanings ───────────────────────────────────────────────────

#[tokio::test]
async fn two_members_record_independent_meanings_and_the_same_spelling_is_never_merged() {
    let f = Fixture::new().await;
    let first = f.create(A, "Account", "A billing entity").await;
    assert_eq!((first.concept, first.meaning, first.version), (1, 1, 1));
    let second = f.add(B, 1, "A login identity").await;
    assert_eq!((second.concept, second.meaning, second.version), (1, 2, 1));
    // The same spelling again is a separate concept, with the next meaning
    // number of the topic.
    let third = f.create(B, "Account", "A ledger account").await;
    assert_eq!((third.concept, third.meaning, third.version), (2, 3, 1));
    // Even the same spelling and the same meaning text stay separate.
    let fourth = f.create(A, "Account", "A billing entity").await;
    assert_eq!((fourth.concept, fourth.meaning), (3, 4));

    let read = f.read(OWNER).await;
    assert_eq!(read.schema_version, 1);
    assert_eq!(read.concepts.len(), 3);
    assert_eq!(
        read.concepts
            .iter()
            .map(|concept| (
                concept.concept,
                concept.term.as_str(),
                concept.recorded_by.as_str()
            ))
            .collect::<Vec<_>>(),
        vec![
            (1, "Account", "zara"),
            (2, "Account", "mina"),
            (3, "Account", "zara")
        ]
    );
    let meanings = |concept: usize| -> Vec<(u64, &str, &str)> {
        read.concepts[concept]
            .meanings
            .iter()
            .map(|meaning| {
                (
                    meaning.meaning,
                    meaning.current.text.as_str(),
                    meaning.current.recorded_by.as_str(),
                )
            })
            .collect()
    };
    assert_eq!(
        meanings(0),
        vec![
            (1, "A billing entity", "zara"),
            (2, "A login identity", "mina")
        ]
    );
    assert_eq!(meanings(1), vec![(3, "A ledger account", "mina")]);
    assert_eq!(meanings(2), vec![(4, "A billing entity", "zara")]);
    for concept in &read.concepts {
        for meaning in &concept.meanings {
            assert_eq!(meaning.current.version, 1);
            assert_eq!(meaning.current.reason, None);
            assert!(meaning.previous.is_empty());
            assert!(meaning.current.sources.is_empty());
        }
    }
    // Three events on the concept stream, one per command, none on the topic
    // stream; the topic version never moved.
    let events = f.concept_events();
    assert_eq!(events.len(), 4);
    assert!(events
        .iter()
        .all(|recorded| recorded.header.stream_id == concept_stream_id(f.topic)));
    assert_eq!(read.topic_version, f.read(A).await.topic_version);
    // Every member reads the same shared content.
    assert_eq!(f.read(OWNER).await, f.read(A).await);
    assert_eq!(f.read(A).await, f.read(B).await);
}

#[tokio::test]
async fn a_member_corrects_another_members_meaning_and_nothing_else_changes() {
    let f = Fixture::new().await;
    f.create(A, "Account", "A billing entity").await;
    f.add(B, 1, "A login identity").await;
    let before = f.read(OWNER).await;
    let fact = f.statement(OWNER).await;
    let candidates = f.read(B).await;
    let mut request = f.correct_request(
        1,
        1,
        1,
        "A paying customer organisation",
        "Billing is per customer",
    );
    request.candidate_snapshot = candidates.candidate_snapshot;
    request.sources = vec![statement(fact, 1)];
    let receipt = correct_meaning(&f.ports(), &human(B), request)
        .await
        .unwrap();
    assert_eq!(
        (receipt.concept, receipt.meaning, receipt.version),
        (1, 1, 2)
    );

    let read = f.read(OWNER).await;
    let meaning = &read.concepts[0].meanings[0];
    // The current version is the corrector's, with the reason and its sources.
    assert_eq!(meaning.current.version, 2);
    assert_eq!(meaning.current.text, "A paying customer organisation");
    assert_eq!(meaning.current.recorded_by, "mina");
    assert_eq!(
        meaning.current.reason.as_deref(),
        Some("Billing is per customer")
    );
    assert_eq!(meaning.current.sources.len(), 1);
    assert_eq!(
        meaning.current.sources[0].kind,
        ConceptSourceKindWire::Statement
    );
    assert_eq!(meaning.current.sources[0].handle, fact);
    assert_eq!(meaning.current.sources[0].title, None);
    assert_eq!(
        (
            meaning.current.sources[0].version,
            meaning.current.sources[0].current_version
        ),
        (1, 1)
    );
    // The earlier version is kept whole: text, author, no reason.
    assert_eq!(meaning.previous.len(), 1);
    assert_eq!(meaning.previous[0].version, 1);
    assert_eq!(meaning.previous[0].text, "A billing entity");
    assert_eq!(meaning.previous[0].recorded_by, "zara");
    assert_eq!(meaning.previous[0].reason, None);
    assert!(meaning.previous[0].sources.is_empty());
    // The other meaning and the concept's term and creator are untouched.
    assert_eq!(read.concepts[0].meanings[1], before.concepts[0].meanings[1]);
    assert_eq!(read.concepts[0].term, "Account");
    assert_eq!(read.concepts[0].recorded_by, "zara");

    // A second correction by the original author keeps both earlier versions,
    // newest first, each with its own recorder and reason.
    f.correct(A, (1, 1, 2), "A customer organisation that pays", "Shorter")
        .await;
    let read = f.read(OWNER).await;
    let meaning = &read.concepts[0].meanings[0];
    assert_eq!(meaning.current.version, 3);
    assert_eq!(
        meaning
            .previous
            .iter()
            .map(|v| (v.version, v.recorded_by.as_str(), v.reason.as_deref()))
            .collect::<Vec<_>>(),
        vec![
            (2, "mina", Some("Billing is per customer")),
            (1, "zara", None)
        ]
    );
    assert_eq!(f.concept_events().len(), 4);
}

#[tokio::test]
async fn the_batch_holds_one_event_and_exactly_the_bodies_and_declares_the_streams() {
    let f = Fixture::new().await;
    let recording = Recording::new(&f);
    let ports = TopicCommandPorts {
        commit: &recording,
        reads: &recording,
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let before = f.store.event_count();
    let created = create_concept(
        &ports,
        &human(A),
        f.create_request("  Account  ", "A billing entity\nwith lines"),
    )
    .await
    .unwrap();
    assert_eq!(recording.snapshots(), 1, "one snapshot per command");
    let batch = recording.batch();
    assert_eq!(batch.events.len(), 1);
    assert_eq!(batch.content_writes.len(), 2, "term and meaning");
    assert_eq!(f.store.event_count(), before + 1);
    // No source: the topic and the concept streams only, no topic-wide guard.
    assert!(batch.topic_guard.is_none());
    let mut streams: Vec<_> = batch
        .expected_versions
        .iter()
        .map(|e| e.stream_id)
        .collect();
    streams.sort();
    let mut expected = vec![f.topic, concept_stream_id(f.topic)];
    expected.sort();
    assert_eq!(streams, expected);
    let topic_version = batch
        .expected_versions
        .iter()
        .find(|e| e.stream_id == f.topic)
        .unwrap()
        .version;
    assert_eq!(
        batch
            .expected_versions
            .iter()
            .find(|e| e.stream_id == concept_stream_id(f.topic))
            .unwrap()
            .version,
        0
    );
    let DomainEvent::Concept(ConceptEvent::ConceptCreated(event)) = &batch.events[0].event else {
        panic!("a concept event");
    };
    // Bodies are the trimmed texts behind version 1 references; the event
    // holds references only.
    assert_eq!(f.store.content(&event.term).as_deref(), Some("Account"));
    assert_eq!(
        f.store.content(&event.text).as_deref(),
        Some("A billing entity\nwith lines")
    );
    assert_eq!(
        (event.term.version, event.text.version, event.version),
        (1, 1, 1)
    );
    assert_eq!(event.author, id(A));
    assert_eq!(event.topic_version, topic_version);
    assert!(!json(event_of(&batch.events[0])).contains("Account"));
    assert_eq!(batch.events[0].header.stream_id, concept_stream_id(f.topic));
    assert_eq!(batch.events[0].header.actor.id, id(A).to_string());
    // The receipt is the numbers and the cursor only.
    assert_eq!(
        (created.concept, created.meaning, created.version),
        (1, 1, 1)
    );
    assert!(!created.cursor.is_empty());

    let recording = Recording::new(&f);
    let ports = TopicCommandPorts {
        commit: &recording,
        reads: &recording,
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    add_meaning(&ports, &human(B), f.add_request(1, "A login identity"))
        .await
        .unwrap();
    assert_eq!(
        recording.batch().content_writes.len(),
        1,
        "the meaning only"
    );
    let recording = Recording::new(&f);
    let ports = TopicCommandPorts {
        commit: &recording,
        reads: &recording,
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    correct_meaning(
        &ports,
        &human(B),
        f.correct_request(1, 1, 1, "A paying organisation", "Billing"),
    )
    .await
    .unwrap();
    let batch = recording.batch();
    assert_eq!(batch.content_writes.len(), 2, "the meaning and the reason");
    assert_eq!(
        batch
            .expected_versions
            .iter()
            .find(|e| e.stream_id == concept_stream_id(f.topic))
            .unwrap()
            .version,
        2
    );
}

// ── validation ─────────────────────────────────────────────────────────────

#[tokio::test]
async fn invalid_text_and_source_lists_are_refused_before_any_port_call() {
    let f = Fixture::new().await;
    f.create(A, "Account", "A billing entity").await;
    let events = f.store.event_count();
    let recording = Recording::new(&f);
    let ports = TopicCommandPorts {
        commit: &recording,
        reads: &recording,
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let chars = |n: usize| "a".repeat(n);
    let term_empty = MessageCodeWire::Required {
        field: RefusalFieldWire::Term,
    };
    let term_control = MessageCodeWire::ControlCharacters {
        field: RefusalFieldWire::Term,
    };
    let term_long = MessageCodeWire::TooLong {
        field: RefusalFieldWire::Term,
        limit: 120,
    };
    let text_empty = MessageCodeWire::Required {
        field: RefusalFieldWire::Meaning,
    };
    let text_control = MessageCodeWire::ControlCharacters {
        field: RefusalFieldWire::Meaning,
    };
    let text_long = MessageCodeWire::TooLong {
        field: RefusalFieldWire::Meaning,
        limit: 4000,
    };
    let reason_empty = MessageCodeWire::Required {
        field: RefusalFieldWire::CorrectionReason,
    };
    let reason_control = MessageCodeWire::ControlCharacters {
        field: RefusalFieldWire::CorrectionReason,
    };
    let reason_long = MessageCodeWire::TooLong {
        field: RefusalFieldWire::CorrectionReason,
        limit: 1000,
    };
    // A control character is refused on the RAW text, so one at either end
    // (which trimming would remove) is still refused; so is a line feed in a
    // one-line term, while the multi-line fields accept a line feed.
    for (term, message) in [
        ("", term_empty),
        ("   ", term_empty),
        ("\u{7}Account", term_control),
        ("Account\u{7}", term_control),
        ("Acc\u{0}ount", term_control),
        ("Account\n", term_control),
        ("\nAccount", term_control),
        ("Ac\tcount", term_control),
        ("\u{85}Account", term_control),
    ] {
        assert_eq!(
            create_concept(&ports, &human(A), f.create_request(term, "Meaning")).await,
            Err(invalid(message)),
            "term {term:?}"
        );
    }
    let long_term = chars(121);
    assert_eq!(
        create_concept(&ports, &human(A), f.create_request(&long_term, "Meaning")).await,
        Err(invalid(term_long))
    );
    for (text, message) in [
        ("", text_empty),
        (" \n ", text_empty),
        ("\u{7}Meaning", text_control),
        ("Meaning\u{7}", text_control),
        ("Meaning\t", text_control),
        ("Meaning\r\n", text_control),
    ] {
        assert_eq!(
            create_concept(&ports, &human(A), f.create_request("Account", text)).await,
            Err(invalid(message)),
            "text {text:?}"
        );
        assert_eq!(
            add_meaning(&ports, &human(A), f.add_request(1, text)).await,
            Err(invalid(message)),
            "add {text:?}"
        );
        assert_eq!(
            correct_meaning(&ports, &human(A), f.correct_request(1, 1, 1, text, "Why")).await,
            Err(invalid(message)),
            "correct {text:?}"
        );
    }
    let long_text = chars(4001);
    assert_eq!(
        create_concept(&ports, &human(A), f.create_request("Account", &long_text)).await,
        Err(invalid(text_long))
    );
    assert_eq!(
        add_meaning(&ports, &human(A), f.add_request(1, &long_text)).await,
        Err(invalid(text_long))
    );
    for (reason, message) in [
        ("", reason_empty),
        ("  ", reason_empty),
        ("\u{7}Why", reason_control),
        ("Why\u{7}", reason_control),
        ("Why\t", reason_control),
    ] {
        assert_eq!(
            correct_meaning(&ports, &human(A), f.correct_request(1, 1, 1, "New", reason)).await,
            Err(invalid(message)),
            "reason {reason:?}"
        );
    }
    let long_reason = chars(1001);
    assert_eq!(
        correct_meaning(
            &ports,
            &human(A),
            f.correct_request(1, 1, 1, "New", &long_reason)
        )
        .await,
        Err(invalid(reason_long))
    );
    // Source lists: eleven, a duplicate, a zero handle or version.
    let eleven: Vec<_> = (1..=11).map(|n| statement(n, 1)).collect();
    let mut create = f.create_request("Account", "Meaning");
    create.sources = eleven.clone();
    assert_eq!(
        create_concept(&ports, &human(A), create).await,
        Err(invalid(MessageCodeWire::TooManySources))
    );
    let mut add = f.add_request(1, "Meaning");
    add.sources = vec![statement(1, 1), statement(1, 1)];
    assert_eq!(
        add_meaning(&ports, &human(A), add).await,
        Err(invalid(MessageCodeWire::DuplicateSource))
    );
    let mut correct = f.correct_request(1, 1, 1, "New", "Why");
    correct.sources = vec![material(2, 1), material(2, 3)];
    assert_eq!(
        correct_meaning(&ports, &human(A), correct).await,
        Err(invalid(MessageCodeWire::DuplicateSource))
    );
    for zero in [
        statement(0, 1),
        statement(1, 0),
        material(0, 1),
        material(1, 0),
    ] {
        let mut add = f.add_request(1, "Meaning");
        add.sources = vec![zero];
        assert_eq!(
            add_meaning(&ports, &human(A), add).await,
            Err(invalid(SOURCE_UNAVAILABLE))
        );
    }
    // A non-person is refused before any read, too.
    assert_eq!(
        create_concept(
            &ports,
            &principal(A, ActorKind::Agent),
            f.create_request("Account", "Meaning")
        )
        .await,
        Err(invalid(NOT_PERSON))
    );
    assert_eq!(recording.calls(), 0, "no port was touched");
    assert_eq!(f.store.event_count(), events, "nothing was written");
}

#[tokio::test]
async fn the_boundary_lengths_and_ten_sources_are_accepted() {
    let f = Fixture::new().await;
    let mut ids = Vec::new();
    for _ in 0..10 {
        ids.push(f.statement(OWNER).await);
    }
    let candidates = f.read(A).await;
    assert_eq!(candidates.statement_candidates.len(), 10);
    let mut request = f.create_request(&"t".repeat(120), &"m".repeat(4000));
    request.candidate_snapshot = candidates.candidate_snapshot;
    request.sources = ids.iter().map(|n| statement(*n, 1)).collect();
    let receipt = create_concept(&f.ports(), &human(A), request)
        .await
        .unwrap();
    assert_eq!((receipt.concept, receipt.meaning), (1, 1));
    let read = f.read(A).await;
    assert_eq!(read.concepts[0].term.chars().count(), 120);
    assert_eq!(
        read.concepts[0].meanings[0].current.text.chars().count(),
        4000
    );
    assert_eq!(read.concepts[0].meanings[0].current.sources.len(), 10);
    f.correct(A, (1, 1, 1), &"n".repeat(4000), &"r".repeat(1000))
        .await;
    // Surrounding whitespace is trimmed, and interior line feeds are kept in
    // the multi-line fields.
    f.create(B, "  Padded  ", "  line one\nline two  ").await;
    let read = f.read(A).await;
    assert_eq!(read.concepts[1].term, "Padded");
    assert_eq!(
        read.concepts[1].meanings[0].current.text,
        "line one\nline two"
    );
}

#[tokio::test]
async fn a_missing_target_is_one_fixed_invalid_and_a_stale_version_conflicts_without_a_write() {
    let f = Fixture::new().await;
    f.create(A, "Account", "A billing entity").await;
    f.create(B, "Order", "A purchase").await;
    f.correct(B, (1, 1, 1), "A paying organisation", "Billing")
        .await;
    let events = f.store.event_count();
    let ports = f.ports();
    let (fixture, ports_ref) = (&f, &ports);
    let attempt = |concept, meaning, version| async move {
        correct_meaning(
            ports_ref,
            &human(B),
            fixture.correct_request(concept, meaning, version, "New", "Why"),
        )
        .await
    };
    // A concept or meaning that does not exist, and a meaning under another
    // concept.
    for (concept, meaning) in [(9, 1), (1, 9), (2, 1), (1, 2), (0, 0)] {
        assert_eq!(
            attempt(concept, meaning, 2).await,
            Err(invalid(NO_TARGET)),
            "{concept}/{meaning}"
        );
    }
    assert_eq!(
        add_meaning(&f.ports(), &human(B), f.add_request(9, "x")).await,
        Err(invalid(NO_TARGET))
    );
    // Stale, future and zero versions are a Conflict.
    for version in [1, 3, 0, u64::MAX] {
        assert_eq!(
            attempt(1, 1, version).await,
            Err(WorkbenchError::Conflict),
            "version {version}"
        );
    }
    assert_eq!(f.store.event_count(), events);
    assert_eq!(f.read(A).await.concepts[0].meanings[0].current.version, 2);
}

// ── authorization and replay ───────────────────────────────────────────────

#[tokio::test]
async fn a_non_member_and_a_missing_topic_are_the_same_not_found_with_no_trace() {
    let f = Fixture::new().await;
    f.create(A, "Account", "A billing entity").await;
    let events = f.store.event_count();
    let not_found = Err(WorkbenchError::NotFound);
    let mut create = f.create_request("Account", "Meaning");
    assert_eq!(
        create_concept(&f.ports(), &human(OUTSIDER), create.clone()).await,
        not_found
    );
    create.topic_id = id(0xDEAD);
    assert_eq!(
        create_concept(&f.ports(), &human(A), create).await,
        not_found
    );
    let mut add = f.add_request(1, "Meaning");
    assert_eq!(
        add_meaning(&f.ports(), &human(OUTSIDER), add.clone()).await,
        not_found
    );
    add.topic_id = id(0xDEAD);
    assert_eq!(add_meaning(&f.ports(), &human(A), add).await, not_found);
    let mut correct = f.correct_request(1, 1, 1, "New", "Why");
    assert_eq!(
        correct_meaning(&f.ports(), &human(OUTSIDER), correct.clone()).await,
        not_found
    );
    correct.topic_id = id(0xDEAD);
    assert_eq!(
        correct_meaning(&f.ports(), &human(A), correct).await,
        not_found
    );
    // A principal that is not an account id is not found, too.
    let mut stranger = human(A);
    stranger.actor.id = "not-a-uuid".into();
    assert_eq!(
        create_concept(
            &f.ports(),
            &stranger,
            f.create_request("Account", "Meaning")
        )
        .await,
        not_found
    );
    // The read answers a non-member, a missing topic alike.
    for (viewer, topic) in [(OUTSIDER, f.topic), (A, id(0xDEAD))] {
        assert_eq!(
            f.service()
                .read_reflected(id(viewer), topic)
                .await
                .map(|_| ()),
            Err(WorkbenchError::NotFound)
        );
    }
    assert_eq!(f.store.event_count(), events);
}

#[tokio::test]
async fn a_retry_is_served_only_to_a_current_member_and_never_writes_twice() {
    let f = Fixture::new().await;
    let request = f.create_request("Account", "A billing entity");
    let receipt = create_concept(&f.ports(), &human(A), request.clone())
        .await
        .unwrap();
    let events = f.store.event_count();
    // Whatever changed since, the identical retry is the original receipt.
    f.add(B, 1, "A login identity").await;
    let events = events + 1;
    let retried = create_concept(&f.ports(), &human(A), request.clone())
        .await
        .unwrap();
    assert_eq!(retried, receipt);
    assert_eq!(f.store.event_count(), events);
    // Whitespace-only differences normalize to the same command.
    let mut spaced = request.clone();
    spaced.term = "  Account ".into();
    assert_eq!(
        create_concept(&f.ports(), &human(A), spaced).await.unwrap(),
        receipt
    );
    // The same key with another input is a Conflict, never a second record.
    let mut other = request.clone();
    other.text = "Something else".into();
    assert_eq!(
        create_concept(&f.ports(), &human(A), other).await,
        Err(WorkbenchError::Conflict)
    );
    let mut other = request.clone();
    other.term = "Another".into();
    assert_eq!(
        create_concept(&f.ports(), &human(A), other).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), events);
    // Add and correct replay the same way.
    let add = f.add_request(1, "Third");
    let added = add_meaning(&f.ports(), &human(A), add.clone())
        .await
        .unwrap();
    let correct = f.correct_request(1, 1, 1, "Fixed", "Why");
    let corrected = correct_meaning(&f.ports(), &human(A), correct.clone())
        .await
        .unwrap();
    let events = f.store.event_count();
    assert_eq!(
        add_meaning(&f.ports(), &human(A), add.clone())
            .await
            .unwrap(),
        added
    );
    // The correction's version is stale by now, yet its retry is the receipt.
    assert_eq!(
        correct_meaning(&f.ports(), &human(A), correct.clone())
            .await
            .unwrap(),
        corrected
    );
    let mut changed = add.clone();
    changed.concept = 2;
    assert_eq!(
        add_meaning(&f.ports(), &human(A), changed).await,
        Err(WorkbenchError::Conflict)
    );
    let mut changed = correct.clone();
    changed.reason = "Another reason".into();
    assert_eq!(
        correct_meaning(&f.ports(), &human(A), changed).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), events);
    // A removed member's retry is `not found`, whatever succeeded before, and
    // writes nothing; the other member's own command identity is separate.
    f.member(A, MembershipAction::Remove).await;
    let events = f.store.event_count();
    for attempt in [
        create_concept(&f.ports(), &human(A), request.clone())
            .await
            .map(|_| ()),
        add_meaning(&f.ports(), &human(A), add.clone())
            .await
            .map(|_| ()),
        correct_meaning(&f.ports(), &human(A), correct.clone())
            .await
            .map(|_| ()),
    ] {
        assert_eq!(attempt, Err(WorkbenchError::NotFound));
    }
    assert_eq!(f.store.event_count(), events);
    // The removed author's name reads as a former member; the content stays.
    let read = f.read(B).await;
    assert_eq!(read.concepts[0].recorded_by, "a former member");
    assert_eq!(f.read_result(A).await, Err(WorkbenchError::NotFound));
    // The same command id by another member is a different command.
    let by_b = create_concept(&f.ports(), &human(B), request)
        .await
        .unwrap();
    assert_eq!(by_b.concept, 2);
}

// ── atomicity ──────────────────────────────────────────────────────────────

#[derive(Clone, Copy, Debug)]
enum Command {
    Create,
    Add,
    Correct,
}

async fn run(
    f: &Fixture,
    ports: &TopicCommandPorts<'_>,
    who: u128,
    command: Command,
    request_id: Uuid,
) -> Result<ConceptReceipt, WorkbenchError> {
    match command {
        Command::Create => {
            let mut request = f.create_request("Order", "A purchase");
            request.command_id = request_id;
            create_concept(ports, &human(who), request).await
        }
        Command::Add => {
            let mut request = f.add_request(1, "A login identity");
            request.command_id = request_id;
            add_meaning(ports, &human(who), request).await
        }
        Command::Correct => {
            let mut request = f.correct_request(1, 1, 1, "A paying organisation", "Billing");
            request.command_id = request_id;
            correct_meaning(ports, &human(who), request).await
        }
    }
}

#[tokio::test]
async fn a_failed_commit_leaves_no_event_body_or_receipt_and_the_same_retry_succeeds() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::ProjectionUpdate,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        for command in [Command::Create, Command::Add, Command::Correct] {
            let f = Fixture::new().await;
            f.create(A, "Account", "A billing entity").await;
            let events = f.store.event_count();
            let request_id = f.command();
            let recording = Recording::new(&f);
            let ports = TopicCommandPorts {
                commit: &recording,
                reads: &recording,
                ids: &f.ids,
                clock: f.clock.as_ref(),
            };
            f.store.fail_next_commit_at(stage);
            assert_eq!(
                run(&f, &ports, B, command, request_id).await,
                Err(WorkbenchError::Unavailable),
                "{stage:?}/{command:?}"
            );
            assert_eq!(f.store.event_count(), events, "{stage:?}/{command:?}");
            let failed = recording.batch();
            assert!(!failed.content_writes.is_empty());
            for write in &failed.content_writes {
                assert_eq!(
                    f.store.content(&write.reference),
                    None,
                    "{stage:?}/{command:?}: a body leaked"
                );
            }
            // No receipt was kept: the same request now records exactly once
            // and its retry is that receipt.
            let retried = run(&f, &f.ports(), B, command, request_id).await.unwrap();
            assert_eq!(f.store.event_count(), events + 1, "{stage:?}/{command:?}");
            assert_eq!(
                run(&f, &f.ports(), B, command, request_id).await.unwrap(),
                retried
            );
            assert_eq!(f.store.event_count(), events + 1);
        }
    }
}

// ── concurrency ────────────────────────────────────────────────────────────

/// Runs `attempt` as `who` with its commit held, runs `other` and releases it,
/// returning the attempt's outcome.
async fn held_across<F, Fut>(
    f: &Arc<Fixture>,
    who: u128,
    command: Command,
    request_id: Uuid,
    other: F,
) -> Result<ConceptReceipt, WorkbenchError>
where
    F: FnOnce() -> Fut,
    Fut: Future<Output = ()>,
{
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending =
        tokio::spawn(async move { run(&writer, &writer.ports(), who, command, request_id).await });
    hold.wait_held().await;
    other().await;
    hold.release();
    pending.await.unwrap()
}

#[tokio::test]
async fn a_concurrent_write_to_the_concept_stream_or_the_membership_conflicts_the_commit() {
    for command in [Command::Create, Command::Add, Command::Correct] {
        // Another member records on the concept stream after the judgement.
        let f = Arc::new(Fixture::new().await);
        f.create(A, "Account", "A billing entity").await;
        let events = f.store.event_count();
        let request_id = f.command();
        let outcome = held_across(&f, B, command, request_id, || async {
            f.create(OWNER, "Other", "Something").await;
        })
        .await;
        assert_eq!(outcome, Err(WorkbenchError::Conflict), "{command:?}");
        assert_eq!(
            f.store.event_count(),
            events + 1,
            "only the competitor wrote"
        );
        // The same request, retried after the competitor, is judged afresh.
        let retried = run(&f, &f.ports(), B, command, request_id).await.unwrap();
        assert_eq!(f.store.event_count(), events + 2);
        assert_eq!(
            run(&f, &f.ports(), B, command, request_id).await.unwrap(),
            retried
        );

        // The author is removed after the judgement.
        let f = Arc::new(Fixture::new().await);
        f.create(A, "Account", "A billing entity").await;
        let events = f.store.event_count();
        let request_id = f.command();
        let outcome = held_across(&f, B, command, request_id, || async {
            f.member(B, MembershipAction::Remove).await;
        })
        .await;
        assert_eq!(outcome, Err(WorkbenchError::Conflict), "{command:?}");
        assert_eq!(f.store.event_count(), events + 1, "only the removal wrote");
    }
}

#[tokio::test]
async fn two_corrections_from_the_same_version_record_exactly_one() {
    let f = Arc::new(Fixture::new().await);
    f.create(A, "Account", "A billing entity").await;
    let first = f.correct_request(1, 1, 1, "First view", "One");
    let second = f.correct_request(1, 1, 1, "Second view", "Two");
    let winner = correct_meaning(&f.ports(), &human(A), first).await.unwrap();
    assert_eq!(winner.version, 2);
    assert_eq!(
        correct_meaning(&f.ports(), &human(B), second).await,
        Err(WorkbenchError::Conflict)
    );
    let read = f.read(OWNER).await;
    assert_eq!(read.concepts[0].meanings[0].current.text, "First view");
    assert_eq!(read.concepts[0].meanings[0].previous.len(), 1);
}

#[tokio::test]
async fn a_command_without_sources_does_not_conflict_with_unrelated_topic_activity() {
    let f = Arc::new(Fixture::new().await);
    f.create(A, "Account", "A billing entity").await;
    let request_id = f.command();
    // A material, a statement and a private material registered after the
    // judgement touch no stream the command declares and it has no topic-wide
    // guard.
    let outcome = held_across(&f, B, Command::Add, request_id, || async {
        f.register(OWNER, "Late notes", "Topic members").await;
        f.statement(OWNER).await;
        f.register(A, "Private late notes", "Only me").await;
    })
    .await;
    assert_eq!(outcome.map(|receipt| receipt.meaning), Ok(2));
}

#[tokio::test]
async fn a_command_that_chooses_sources_conflicts_with_anything_the_topic_records_after_it() {
    for other in 0..3 {
        let f = Arc::new(Fixture::new().await);
        let shared = f.register(OWNER, "Pilot log", "Topic members").await;
        let candidates = f.read(A).await;
        let handle = candidates.material_candidates[0].handle;
        let events = f.store.event_count();
        let mut request = f.create_request("Account", "A billing entity");
        request.candidate_snapshot = candidates.candidate_snapshot;
        request.sources = vec![material(handle, 1)];
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let pending = tokio::spawn({
            let request = request.clone();
            async move { create_concept(&writer.ports(), &human(A), request).await }
        });
        hold.wait_held().await;
        match other {
            // A revision of the cited material (its own stream moved).
            0 => f.revise(OWNER, shared, 1).await,
            // A new material no one cites: only the topic-wide guard sees it.
            1 => {
                f.register(OWNER, "Late notes", "Topic members").await;
            }
            // A new client statement.
            _ => {
                f.statement(OWNER).await;
            }
        }
        hold.release();
        assert_eq!(
            pending.await.unwrap(),
            Err(WorkbenchError::Conflict),
            "other {other}"
        );
        assert!(f.store.event_count() > events, "the competitor wrote");
        assert!(f.concept_events().is_empty(), "nothing was recorded");
    }
}

// ── sources ────────────────────────────────────────────────────────────────

fn candidate_titles(read: &ConceptsWire) -> Vec<&str> {
    read.material_candidates
        .iter()
        .map(|candidate| candidate.title.as_str())
        .collect()
}

fn handle_titled(read: &ConceptsWire, title: &str) -> u64 {
    read.material_candidates
        .iter()
        .find(|candidate| candidate.title == title)
        .unwrap_or_else(|| panic!("no candidate {title}: {:?}", candidate_titles(read)))
        .handle
}

#[tokio::test]
async fn statements_and_materials_are_cited_by_number_and_version_and_declare_their_streams() {
    let f = Fixture::new().await;
    let pilot = f.register(OWNER, "Pilot log", "Topic members").await;
    let fact = f.statement(OWNER).await;
    let read = f.read(A).await;
    assert_eq!(read.material_candidates.len(), 1);
    assert_eq!(read.statement_candidates.len(), 1);
    assert_eq!(read.statement_candidates[0].statement, fact);
    let handle = handle_titled(&read, "Pilot log");
    assert_eq!(handle, 1);

    let recording = Recording::new(&f);
    let ports = TopicCommandPorts {
        commit: &recording,
        reads: &recording,
        ids: &f.ids,
        clock: f.clock.as_ref(),
    };
    let mut request = f.create_request("Account", "A billing entity");
    request.candidate_snapshot = read.candidate_snapshot;
    request.sources = vec![material(handle, 1), statement(fact, 1)];
    create_concept(&ports, &human(A), request).await.unwrap();
    assert_eq!(recording.snapshots(), 1, "one snapshot per command");
    let batch = recording.batch();
    // The cited streams are declared at the versions the command judged, and
    // the whole topic is guarded at the snapshot's position.
    let guard = batch.topic_guard.as_ref().expect("a topic-wide guard");
    assert_eq!(guard.topic_id, f.topic);
    assert!(matches!(guard.scope, TopicSnapshotGuardScope::All));
    let declared: BTreeSet<Uuid> = batch
        .expected_versions
        .iter()
        .map(|e| e.stream_id)
        .collect();
    assert_eq!(
        declared,
        BTreeSet::from([
            f.topic,
            concept_stream_id(f.topic),
            ideapot_application::client_relay_stream_id(f.topic),
            pilot
        ])
    );
    let DomainEvent::Concept(ConceptEvent::ConceptCreated(event)) = &batch.events[0].event else {
        panic!("a concept event");
    };
    // Sources are internal references in request order, never text.
    assert_eq!(
        event.sources,
        vec![
            ConceptSource::Material {
                material_id: pilot,
                version: 1
            },
            ConceptSource::ClientStatement {
                statement: fact,
                version: 1
            }
        ]
    );
    let read = f.read(B).await;
    let sources = &read.concepts[0].meanings[0].current.sources;
    assert_eq!(sources.len(), 2);
    assert_eq!(
        (
            sources[0].kind,
            sources[0].title.as_deref(),
            sources[0].version,
            sources[0].current_version
        ),
        (ConceptSourceKindWire::Material, Some("Pilot log"), 1, 1)
    );
    assert_eq!(
        (
            sources[1].kind,
            sources[1].handle,
            sources[1].title.as_deref()
        ),
        (ConceptSourceKindWire::Statement, fact, None)
    );
    assert!(!has_uuid(&json(&read)), "no id leaves the server");
}

#[tokio::test]
async fn an_unusable_or_stale_source_is_the_one_fixed_unavailable_and_a_changed_set_conflicts() {
    let f = Fixture::new().await;
    let pilot = f.register(OWNER, "Pilot log", "Topic members").await;
    let fact = f.statement(OWNER).await;
    let read = f.read(A).await;
    let choose = |read: &ConceptsWire, sources: Vec<ConceptSourceChoiceWire>| {
        let mut request = f.create_request("Account", "A billing entity");
        request.candidate_snapshot = read.candidate_snapshot;
        request.sources = sources;
        request
    };
    let events = f.store.event_count();
    // Missing statement, a statement version that is not current, handles
    // outside the candidates, a material version that is not current.
    for sources in [
        vec![statement(99, 1)],
        vec![statement(fact, 2)],
        vec![material(2, 1)],
        vec![material(u64::MAX, 1)],
        vec![material(1, 2)],
    ] {
        assert_eq!(
            create_concept(&f.ports(), &human(A), choose(&read, sources.clone())).await,
            Err(invalid(SOURCE_UNAVAILABLE)),
            "{sources:?}"
        );
    }
    // A wrong candidate snapshot is a Conflict, even for valid choices.
    let mut wrong = choose(&read, vec![material(1, 1)]);
    wrong.candidate_snapshot = read.candidate_snapshot.wrapping_add(1);
    assert_eq!(
        create_concept(&f.ports(), &human(A), wrong).await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(f.store.event_count(), events);

    // A change of what the viewer can cite changes the set: a new material, a
    // revision, a corrected statement; the old snapshot then conflicts.
    f.register(OWNER, "Late notes", "Topic members").await;
    let stale_read = read.clone();
    assert_eq!(
        create_concept(
            &f.ports(),
            &human(A),
            choose(&stale_read, vec![material(1, 1)])
        )
        .await,
        Err(WorkbenchError::Conflict)
    );
    let read = f.read(A).await;
    assert_ne!(read.candidate_snapshot, stale_read.candidate_snapshot);
    f.revise(OWNER, pilot, 1).await;
    let revised = f.read(A).await;
    assert_ne!(revised.candidate_snapshot, read.candidate_snapshot);
    assert_eq!(
        create_concept(&f.ports(), &human(A), choose(&read, vec![material(1, 1)])).await,
        Err(WorkbenchError::Conflict)
    );
    // At the fresh snapshot the old material version is not current.
    assert_eq!(
        create_concept(
            &f.ports(),
            &human(A),
            choose(&revised, vec![material(1, 1)])
        )
        .await,
        Err(invalid(SOURCE_UNAVAILABLE))
    );
    assert!(create_concept(
        &f.ports(),
        &human(A),
        choose(&revised, vec![material(1, 2)])
    )
    .await
    .is_ok());
    // A statement corrected after the read: the old version is unavailable.
    f.correct_statement(OWNER, fact, 1).await;
    let corrected = f.read(A).await;
    assert_eq!(corrected.statement_candidates[0].version, 2);
    assert_eq!(
        create_concept(
            &f.ports(),
            &human(A),
            choose(&corrected, vec![statement(fact, 1)])
        )
        .await,
        Err(invalid(SOURCE_UNAVAILABLE))
    );
    assert!(create_concept(
        &f.ports(),
        &human(A),
        choose(&corrected, vec![statement(fact, 2)])
    )
    .await
    .is_ok());
    // The cited version stays in the history; the read tells it is not current.
    let read = f.read(B).await;
    let source = &read.concepts[0].meanings[0].current.sources[0];
    assert_eq!((source.version, source.current_version), (2, 2));
    f.correct_statement(OWNER, fact, 2).await;
    let source = &f.read(B).await.concepts[1].meanings[0].current.sources[0];
    assert_eq!((source.version, source.current_version), (2, 3));
}

impl Fixture {
    async fn correct_statement(&self, who: u128, statement: u64, version: u64) {
        ideapot_application::correct_client_statement(
            &self.ports(),
            &human(who),
            ideapot_application::CorrectClientStatementRequest {
                topic_id: self.topic,
                command_id: self.command(),
                statement,
                version,
                quote: format!("Accounts are billing entities, take {}", version + 1),
                speaker: "Ms. Han".into(),
                channel: ClientChannel::Email,
                source_time_micros: YESTERDAY,
                reason: "Transcription".into(),
            },
        )
        .await
        .expect("statement correction");
    }
}

/// Everything the viewer's read says about private sources: a control topic
/// where the same members do the same things except the private citation.
async fn private_fixture(cite: bool) -> (Fixture, Uuid) {
    let f = Fixture::new().await;
    f.register(OWNER, "Pilot log", "Topic members").await;
    let private = f.register(A, "A private notes", "Only me").await;
    f.register(B, "B private notes", "Only me").await;
    let read = f.read(A).await;
    let mut request = f.create_request("Account", "A billing entity");
    if cite {
        request.candidate_snapshot = read.candidate_snapshot;
        request.sources = vec![material(handle_titled(&read, "A private notes"), 1)];
    }
    create_concept(&f.ports(), &human(A), request)
        .await
        .unwrap();
    (f, private)
}

#[tokio::test]
async fn a_private_source_is_seen_by_its_owner_only_and_leaves_no_trace_for_anyone_else() {
    let (f, _private) = private_fixture(true).await;
    let (control, _) = private_fixture(false).await;

    // The owner sees the source while it is usable.
    let owner_read = f.read(A).await;
    let sources = &owner_read.concepts[0].meanings[0].current.sources;
    assert_eq!(sources.len(), 1);
    assert_eq!(sources[0].title.as_deref(), Some("A private notes"));
    assert_eq!(
        candidate_titles(&owner_read),
        vec!["Pilot log", "A private notes"]
    );

    // Every other viewer reads exactly what a topic without that citation
    // reads: same concepts, texts, versions, candidates and candidate set.
    for viewer in [OWNER, B] {
        let read = f.read(viewer).await;
        assert_eq!(
            json(&read),
            json(&control.read(viewer).await),
            "viewer {viewer}"
        );
        assert!(read.concepts[0].meanings[0].current.sources.is_empty());
        let wire = json(&read);
        for secret in ["A private notes", "Body of A private notes"] {
            assert!(!wire.contains(secret), "viewer {viewer}: {secret}");
        }
        assert!(!candidate_titles(&read).contains(&"A private notes"));
    }
    // The shared meaning body is there for everyone: explicit, not derived.
    assert_eq!(
        f.read(B).await.concepts[0].meanings[0].current.text,
        "A billing entity"
    );
    // Nothing stored carries the private title or body, only an internal reference.
    let stored = f.concept_stored();
    assert!(!stored.contains("A private notes"));
    assert!(!stored.contains("Body of A private notes"));
    assert!(stored.contains("Material"));
    assert!(!has_uuid(&json(&f.read(B).await)));
    assert!(!has_uuid(&json(&owner_read)));
}

#[tokio::test]
async fn nobody_can_reach_another_members_private_material_by_guessing_a_candidate_number() {
    let (f, _) = private_fixture(true).await;
    let b_read = f.read(B).await;
    // B's candidates: the shared material and B's own private one.
    assert_eq!(
        candidate_titles(&b_read),
        vec!["Pilot log", "B private notes"]
    );
    let ports = f.ports();
    let (fixture, ports_ref, read_ref) = (&f, &ports, &b_read);
    let attempt = |handle: u64| async move {
        let mut request = fixture.add_request(1, "B's meaning");
        request.candidate_snapshot = read_ref.candidate_snapshot;
        request.sources = vec![material(handle, 1)];
        add_meaning(ports_ref, &human(B), request).await
    };
    // Numbers beyond B's own candidates (where A's private material would sit
    // in another numbering) answer exactly like numbers that do not exist.
    let beyond = b_read.material_candidates.len() as u64;
    let hidden_slot = attempt(beyond + 1).await;
    let nowhere = attempt(beyond + 50).await;
    assert_eq!(hidden_slot, Err(invalid(SOURCE_UNAVAILABLE)));
    assert_eq!(hidden_slot, nowhere);
    // B's own private material is usable by B, and only B's read shows it.
    let own = handle_titled(&b_read, "B private notes");
    assert!(attempt(own).await.is_ok());
    let a_view = f.read(A).await;
    assert!(!json(&a_view).contains("B private notes"));
    assert!(!candidate_titles(&a_view).contains(&"B private notes"));
}

#[tokio::test]
async fn hidden_activity_never_moves_another_viewers_candidates_numbers_or_snapshot() {
    let f = Fixture::new().await;
    f.register(OWNER, "Pilot log", "Topic members").await;
    let before = f.read(B).await;
    // Another member registers private materials, revises, withdraws them:
    // none of it is B's to see.
    let private = f.register(A, "A private notes", "Only me").await;
    f.revise(A, private, 1).await;
    f.withdraw(A, private).await;
    let second = f.register(A, "A second private", "Only me").await;
    f.revise(A, second, 1).await;
    let after = f.read(B).await;
    assert_eq!(before.candidate_snapshot, after.candidate_snapshot);
    assert_eq!(before.material_candidates, after.material_candidates);
    assert_eq!(before.statement_candidates, after.statement_candidates);
    // B's command built on the earlier read is still valid.
    let mut request = f.create_request("Account", "A billing entity");
    request.candidate_snapshot = before.candidate_snapshot;
    request.sources = vec![material(1, 1)];
    assert!(create_concept(&f.ports(), &human(B), request).await.is_ok());
}

#[tokio::test]
async fn a_private_material_shared_with_another_member_still_is_not_theirs_to_cite() {
    let (f, private) = private_fixture(true).await;
    let service = SharingService::new(
        f.store.clone(),
        f.store.clone() as Arc<dyn ideapot_application::AiSessionReadPort>,
        f.store.clone(),
    );
    let items = vec![ShareSelectionWire::Material {
        material_id: private,
    }];
    let preview = service
        .preview(
            id(A),
            SharingPreviewRequestWire {
                topic_id: f.topic,
                items: items.clone(),
                recipients: vec![id(B)],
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
        &human(A),
        ShareItemsWire {
            command_id: f.command(),
            topic_id: f.topic,
            items,
            recipients: vec![id(B)],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .expect("share");
    let read = f.read(B).await;
    assert!(!candidate_titles(&read).contains(&"A private notes"));
    assert!(!json(&read).contains("A private notes"));
    assert!(read.concepts[0].meanings[0].current.sources.is_empty());
    // The owner still sees it.
    assert_eq!(
        f.read(A).await.concepts[0].meanings[0]
            .current
            .sources
            .len(),
        1
    );
}

#[tokio::test]
async fn a_source_that_stops_being_usable_disappears_for_everyone_without_a_trace() {
    // Withdrawn private material: gone for its owner, nothing changes for others.
    let (f, private) = private_fixture(true).await;
    let b_before = f.read(B).await;
    f.withdraw(A, private).await;
    let owner = f.read(A).await;
    assert!(owner.concepts[0].meanings[0].current.sources.is_empty());
    assert!(!candidate_titles(&owner).contains(&"A private notes"));
    assert!(!json(&owner).contains("A private notes"));
    assert_eq!(json(&f.read(B).await), json(&b_before));
    // The history keeps the reference: the stored version is unchanged.
    assert_eq!(f.concept_events().len(), 1);
    assert!(f.concept_stored().contains(&private.to_string()));

    // A public material withdrawn: hidden from every viewer, the meaning stays.
    let f = Fixture::new().await;
    let pilot = f.register(OWNER, "Pilot log", "Topic members").await;
    let read = f.read(A).await;
    let mut request = f.create_request("Account", "A billing entity");
    request.candidate_snapshot = read.candidate_snapshot;
    request.sources = vec![material(1, 1)];
    create_concept(&f.ports(), &human(A), request)
        .await
        .unwrap();
    assert_eq!(
        f.read(B).await.concepts[0].meanings[0]
            .current
            .sources
            .len(),
        1
    );
    f.withdraw(OWNER, pilot).await;
    for viewer in [OWNER, A, B] {
        let read = f.read(viewer).await;
        assert!(read.concepts[0].meanings[0].current.sources.is_empty());
        assert!(read.material_candidates.is_empty());
        assert!(!json(&read).contains("Pilot log"), "viewer {viewer}");
        assert_eq!(
            read.concepts[0].meanings[0].current.text,
            "A billing entity"
        );
    }

    // Access lost (the owner of a private source leaves): nobody sees it.
    let (f, _) = private_fixture(true).await;
    f.member(A, MembershipAction::Remove).await;
    for viewer in [OWNER, B] {
        let read = f.read(viewer).await;
        assert!(read.concepts[0].meanings[0].current.sources.is_empty());
        assert!(!json(&read).contains("A private notes"));
        assert_eq!(read.concepts[0].recorded_by, "a former member");
    }
}

#[tokio::test]
async fn a_correction_replaces_the_whole_source_list_and_never_copies_a_private_source() {
    let (f, _) = private_fixture(true).await;
    // B corrects A's meaning; B cannot see A's private source, and the new
    // version lists exactly what B chose (nothing).
    let read = f.read(B).await;
    let mut request = f.correct_request(1, 1, 1, "A paying organisation", "Billing");
    request.candidate_snapshot = read.candidate_snapshot;
    correct_meaning(&f.ports(), &human(B), request)
        .await
        .unwrap();
    let corrected = f.read(B).await.concepts[0].meanings[0].clone();
    assert!(corrected.current.sources.is_empty());
    // The earlier version keeps its own list: the owner still sees it there.
    let owner = f.read(A).await.concepts[0].meanings[0].clone();
    assert!(owner.current.sources.is_empty());
    assert_eq!(owner.previous.len(), 1);
    assert_eq!(owner.previous[0].sources.len(), 1);
    assert_eq!(
        owner.previous[0].sources[0].title.as_deref(),
        Some("A private notes")
    );
    // The viewer who cannot see it reads an empty list there, too.
    assert!(corrected.previous[0].sources.is_empty());
    let events = f.concept_events();
    let DomainEvent::Concept(ConceptEvent::MeaningCorrected(event)) = &events[1].event else {
        panic!("a correction");
    };
    assert!(
        event.sources.is_empty(),
        "nothing was copied from version 1"
    );
    // The owner re-cites the private source in their own correction.
    let read = f.read(A).await;
    let mut request = f.correct_request(1, 1, 2, "Billing party", "Back to the log");
    request.candidate_snapshot = read.candidate_snapshot;
    request.sources = vec![material(handle_titled(&read, "A private notes"), 1)];
    correct_meaning(&f.ports(), &human(A), request)
        .await
        .unwrap();
    let owner = f.read(A).await.concepts[0].meanings[0].clone();
    assert_eq!(owner.current.sources.len(), 1);
    assert_eq!(owner.previous.len(), 2);
    assert!(f.read(B).await.concepts[0].meanings[0]
        .current
        .sources
        .is_empty());
}

// ── read ───────────────────────────────────────────────────────────────────

#[tokio::test]
async fn the_read_takes_one_snapshot_one_light_recheck_and_no_id_leaves() {
    let f = Fixture::new().await;
    let pilot = f.register(OWNER, "Pilot log", "Topic members").await;
    f.statement(OWNER).await;
    let read = f.read(A).await;
    let mut request = f.create_request("Account", "A billing entity");
    request.candidate_snapshot = read.candidate_snapshot;
    request.sources = vec![material(1, 1), statement(1, 1)];
    create_concept(&f.ports(), &human(A), request)
        .await
        .unwrap();
    f.add(B, 1, "A login identity").await;
    f.correct(B, (1, 2, 1), "A sign-in", "Clearer").await;

    let reads = Arc::new(Recording::new(&f));
    let access = Arc::new(AccessCounter {
        store: f.store.clone(),
        calls: AtomicUsize::new(0),
    });
    let service = ConceptService::new(
        reads.clone(),
        access.clone(),
        f.store.clone(),
        f.clock.clone(),
    );
    let (wire, position) = service.read_reflected(id(OWNER), f.topic).await.unwrap();
    assert_eq!(reads.snapshots(), 1, "one full snapshot");
    assert_eq!(access.calls.load(Ordering::SeqCst), 1, "one light recheck");
    assert!(position.0 > 0);
    assert_eq!(wire.read_at_micros, f.clock.now_micros());
    assert!(!has_uuid(&json(&wire)));
    assert!(!json(&wire).contains(&pilot.to_string()));
    // A non-member costs the snapshot only, never the recheck.
    let before = access.calls.load(Ordering::SeqCst);
    assert_eq!(
        service
            .read_reflected(id(OUTSIDER), f.topic)
            .await
            .map(|_| ()),
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(access.calls.load(Ordering::SeqCst), before);
}

#[tokio::test]
async fn a_missing_body_fails_the_whole_read_and_never_reads_as_empty_text() {
    let f = Fixture::new().await;
    let pilot = f.register(OWNER, "Pilot log", "Topic members").await;
    let read = f.read(A).await;
    let mut request = f.create_request("Account", "A billing entity");
    request.candidate_snapshot = read.candidate_snapshot;
    request.sources = vec![material(1, 1)];
    create_concept(&f.ports(), &human(A), request)
        .await
        .unwrap();
    f.correct(B, (1, 1, 1), "A paying organisation", "Billing")
        .await;
    let events = f.concept_events();
    let mut refs = Vec::new();
    for recorded in &events {
        match event_of(recorded) {
            ConceptEvent::ConceptCreated(created) => {
                refs.push(created.term.clone());
                refs.push(created.text.clone());
            }
            ConceptEvent::MeaningCorrected(corrected) => {
                refs.push(corrected.text.clone());
                refs.push(corrected.reason.clone());
            }
            ConceptEvent::MeaningAdded(added) => refs.push(added.text.clone()),
            // This test records no relation or link.
            _ => {}
        }
    }
    assert_eq!(refs.len(), 4);
    for hidden in refs {
        let gated = Arc::new(GatedContent {
            store: f.store.clone(),
            hidden: Mutex::new(BTreeSet::from([(hidden.content_id, hidden.version)])),
        });
        let service = ConceptService::new(f.store.clone(), f.store.clone(), gated, f.clock.clone());
        assert_eq!(
            service.read_reflected(id(A), f.topic).await.map(|_| ()),
            Err(WorkbenchError::Unavailable),
            "{hidden:?}"
        );
    }
    // A missing source title (a candidate's or a cited one's) fails it too.
    let title = f
        .store
        .events()
        .into_iter()
        .find_map(|recorded| match recorded.event {
            DomainEvent::MaterialRegistered(event) if event.material_id == pilot => {
                Some(event.title)
            }
            _ => None,
        })
        .unwrap();
    let gated = Arc::new(GatedContent {
        store: f.store.clone(),
        hidden: Mutex::new(BTreeSet::from([(title.content_id, title.version)])),
    });
    let service = ConceptService::new(f.store.clone(), f.store.clone(), gated, f.clock.clone());
    assert_eq!(
        service.read_reflected(id(A), f.topic).await.map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
}

#[tokio::test]
async fn an_empty_topic_reads_no_concepts_and_topics_are_isolated() {
    let f = Fixture::new().await;
    let read = f.read(A).await;
    assert!(read.concepts.is_empty());
    assert!(read.material_candidates.is_empty());
    assert!(read.statement_candidates.is_empty());
    // A second topic with its own statement and concept.
    let other = f.open("Second").await;
    let first_statement = f.statement(OWNER).await;
    assert_eq!(first_statement, 1);
    let ports = f.ports();
    let record = record_client_opinion(
        &ports,
        &human(OWNER),
        RecordClientOpinionRequest {
            topic_id: other,
            command_id: f.command(),
            quote: "Elsewhere".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: Vec::new(),
        },
    )
    .await
    .unwrap();
    assert_eq!(record.statement, 1, "statement numbers are per topic");
    let mut request = f.create_request("Account", "Elsewhere meaning");
    request.topic_id = other;
    create_concept(&ports, &human(OWNER), request)
        .await
        .unwrap();
    assert!(f.read(A).await.concepts.is_empty());
    let there = f
        .service()
        .read_reflected(id(OWNER), other)
        .await
        .unwrap()
        .0;
    assert_eq!(there.concepts.len(), 1);
    // A member of the first topic only cannot read or write the second.
    assert_eq!(
        f.service().read_reflected(id(A), other).await.map(|_| ()),
        Err(WorkbenchError::NotFound)
    );
    let mut request = f.add_request(1, "Meaning");
    request.topic_id = other;
    assert_eq!(
        add_meaning(&f.ports(), &human(A), request).await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn the_candidate_snapshot_is_a_json_safe_integer_that_names_the_set() {
    let f = Fixture::new().await;
    let mut seen = BTreeSet::new();
    for round in 0..16 {
        let read = f.read(A).await;
        // Exactly representable by a client that reads JSON numbers as doubles
        // (an unmasked 64-bit name would exceed this almost every time).
        assert!(read.candidate_snapshot < (1u64 << 53), "round {round}");
        assert!(
            seen.insert(read.candidate_snapshot),
            "round {round}: every changed set has its own name"
        );
        // Reading again names the same set.
        assert_eq!(f.read(A).await.candidate_snapshot, read.candidate_snapshot);
        f.statement(OWNER).await;
    }
}

impl Fixture {
    /// `who` shares their Only-me `material` with `to` (a grant after any
    /// snapshot taken before it).
    async fn share(&self, who: u128, material: Uuid, to: u128) {
        let service = SharingService::new(
            self.store.clone(),
            self.store.clone() as Arc<dyn ideapot_application::AiSessionReadPort>,
            self.store.clone(),
        );
        let items = vec![ShareSelectionWire::Material {
            material_id: material,
        }];
        let preview = service
            .preview(
                id(who),
                SharingPreviewRequestWire {
                    topic_id: self.topic,
                    items: items.clone(),
                    recipients: vec![id(to)],
                },
            )
            .await
            .expect("share preview");
        handle_share_items(
            ideapot_application::ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: self.store.clone(),
                content: self.store.clone(),
                ids: &self.ids,
                clock: self.clock.as_ref(),
            },
            &human(who),
            ShareItemsWire {
                command_id: self.command(),
                topic_id: self.topic,
                items,
                recipients: vec![id(to)],
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .expect("share");
    }
}

#[tokio::test]
async fn an_identical_retry_of_a_source_command_replays_before_any_source_is_resolved() {
    let f = Fixture::new().await;
    let pilot = f.register(OWNER, "Pilot log", "Topic members").await;
    let private = f.register(A, "A private notes", "Only me").await;
    f.statement(OWNER).await;
    let read = f.read(A).await;
    let with = |read: &ConceptsWire| {
        vec![
            statement(1, 1),
            material(handle_titled(read, "Pilot log"), 1),
            material(handle_titled(read, "A private notes"), 1),
        ]
    };
    let mut create = f.create_request("Account", "A billing entity");
    create.candidate_snapshot = read.candidate_snapshot;
    create.sources = with(&read);
    let created = create_concept(&f.ports(), &human(A), create.clone())
        .await
        .unwrap();
    let mut add = f.add_request(1, "A login identity");
    add.candidate_snapshot = read.candidate_snapshot;
    add.sources = with(&read);
    let added = add_meaning(&f.ports(), &human(A), add.clone())
        .await
        .unwrap();
    let mut correct = f.correct_request(1, 1, 1, "A paying organisation", "Billing");
    correct.candidate_snapshot = read.candidate_snapshot;
    correct.sources = with(&read);
    let corrected = correct_meaning(&f.ports(), &human(A), correct.clone())
        .await
        .unwrap();

    // Everything the sources were judged on changes: the cited private
    // material is withdrawn, the public one revised, a new one registered, a
    // statement corrected. The identical retries are still the original
    // receipts, judged before any source is resolved, and write nothing.
    f.withdraw(A, private).await;
    f.revise(OWNER, pilot, 1).await;
    f.register(OWNER, "Late notes", "Topic members").await;
    f.correct_statement(OWNER, 1, 1).await;
    let before = f.store.event_count();
    assert_eq!(
        create_concept(&f.ports(), &human(A), create.clone()).await,
        Ok(created.clone())
    );
    assert_eq!(
        add_meaning(&f.ports(), &human(A), add.clone()).await,
        Ok(added.clone())
    );
    assert_eq!(
        correct_meaning(&f.ports(), &human(A), correct.clone()).await,
        Ok(corrected.clone())
    );
    assert_eq!(f.store.event_count(), before);
    // Another input under the same key is still a Conflict, not a re-judgement.
    let mut other = create.clone();
    other.sources.pop();
    assert_eq!(
        create_concept(&f.ports(), &human(A), other).await,
        Err(WorkbenchError::Conflict)
    );
    // A removed member's identical retry is `not found`.
    f.member(A, MembershipAction::Remove).await;
    assert_eq!(
        create_concept(&f.ports(), &human(A), create).await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn a_share_after_the_judgement_conflicts_a_source_choosing_command() {
    let f = Arc::new(Fixture::new().await);
    let private = f.register(A, "A private notes", "Only me").await;
    let read = f.read(A).await;
    let mut request = f.create_request("Account", "A billing entity");
    request.candidate_snapshot = read.candidate_snapshot;
    request.sources = vec![material(handle_titled(&read, "A private notes"), 1)];
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending =
        tokio::spawn(async move { create_concept(&writer.ports(), &human(A), request).await });
    hold.wait_held().await;
    // A grant of the cited private material to another member: only the
    // topic-wide guard sees it (no declared stream changes).
    f.share(A, private, B).await;
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert!(f.concept_events().is_empty());
    // Fresh facts: the owner's set is unchanged by the grant, and the same
    // choice now records.
    let read = f.read(A).await;
    let mut request = f.create_request("Account", "A billing entity");
    request.candidate_snapshot = read.candidate_snapshot;
    request.sources = vec![material(handle_titled(&read, "A private notes"), 1)];
    assert!(create_concept(&f.ports(), &human(A), request).await.is_ok());
}

#[tokio::test]
async fn a_superseded_client_statement_is_still_citable_at_its_current_wording() {
    let f = Fixture::new().await;
    let first = f.statement(OWNER).await;
    let supersession = ideapot_application::supersede_client_statement(
        &f.ports(),
        &human(OWNER),
        ideapot_application::SupersedeClientStatementRequest {
            topic_id: f.topic,
            command_id: f.command(),
            supersedes: first,
            quote: "Accounts are legal entities".into(),
            speaker: "Ms. Han".into(),
            channel: ClientChannel::Email,
            source_time_micros: YESTERDAY,
            changes: Vec::new(),
        },
    )
    .await
    .expect("supersession");
    let second = supersession.statement;
    assert_ne!(first, second);
    let before = f.read(A).await;
    assert_eq!(
        before
            .statement_candidates
            .iter()
            .map(|c| (c.statement, c.version))
            .collect::<Vec<_>>(),
        vec![(first, 1), (second, 1)],
        "the superseded statement stays a candidate"
    );
    f.correct_statement(OWNER, first, 1).await;
    let after = f.read(A).await;
    assert_ne!(after.candidate_snapshot, before.candidate_snapshot);
    assert_eq!(
        after
            .statement_candidates
            .iter()
            .map(|c| (c.statement, c.version))
            .collect::<Vec<_>>(),
        vec![(first, 2), (second, 1)]
    );
    // The earlier set is refused, the current one cites both at their
    // current wording versions.
    let mut stale = f.create_request("Account", "A billing entity");
    stale.candidate_snapshot = before.candidate_snapshot;
    stale.sources = vec![statement(first, 1)];
    assert_eq!(
        create_concept(&f.ports(), &human(A), stale).await,
        Err(WorkbenchError::Conflict)
    );
    let mut request = f.create_request("Account", "A billing entity");
    request.candidate_snapshot = after.candidate_snapshot;
    request.sources = vec![statement(first, 1)];
    assert_eq!(
        create_concept(&f.ports(), &human(A), request.clone()).await,
        Err(invalid(SOURCE_UNAVAILABLE))
    );
    request.sources = vec![statement(first, 2), statement(second, 1)];
    create_concept(&f.ports(), &human(A), request)
        .await
        .unwrap();
    let cited = &f.read(B).await.concepts[0].meanings[0].current.sources;
    assert_eq!(
        cited
            .iter()
            .map(|s| (s.handle, s.version, s.current_version))
            .collect::<Vec<_>>(),
        vec![(first, 2, 2), (second, 1, 1)]
    );
}

#[test]
fn the_domain_and_wire_limits_agree() {
    assert_eq!(
        ideapot_application::MAX_SOURCES,
        ideapot_wire::CONCEPT_MAX_SOURCES
    );
    assert_eq!(
        ideapot_wire::CONCEPT_CANDIDATE_SNAPSHOT_MAX,
        (1u64 << 53) - 1
    );
}

#[tokio::test]
async fn a_concept_event_in_another_stream_makes_the_stored_topic_unavailable() {
    let f = Fixture::new().await;
    f.create(A, "Account", "A billing entity").await;
    let events = f.store.events();
    let recorded = events
        .iter()
        .find(|recorded| matches!(recorded.event, DomainEvent::Concept(_)))
        .unwrap()
        .clone();
    // Re-commit the same event on a stream that is not the topic's concept
    // stream: attributed to the topic, never to be skipped.
    let stray = Uuid::from_u128(0xBAD);
    let mut moved = recorded.clone();
    moved.header.stream_id = stray;
    moved.header.event_id = Uuid::from_u128(0xBAD1);
    let committed = f
        .store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ideapot_application::ExpectedStreamVersion {
                stream_id: stray,
                version: 0,
            }],
            events: vec![moved],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: ideapot_application::IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(A),
                    command_type: "Stray".into(),
                    scope_marker: f.topic.to_string(),
                    key: Uuid::from_u128(0xBAD2),
                },
                request_digest: [7; 32],
                result_bytes: Vec::new(),
            },
        })
        .await;
    assert!(committed.is_ok());
    assert_eq!(f.read_result(A).await, Err(WorkbenchError::Unavailable));
    assert_eq!(
        create_concept(&f.ports(), &human(A), f.create_request("Order", "x"))
            .await
            .map(|_| ()),
        Err(WorkbenchError::Unavailable)
    );
}

// ── unconfirmed online materials ───────────────────────────────────────────

/// Commits member A's online material directly, the way a fetch that worked
/// (`issue: None`) or failed (`issue: Some(..)`) records it: registrant-only,
/// and on failure an empty body with no version, format, digest or revision.
async fn commit_online(
    f: &Fixture,
    material: u128,
    title: &str,
    issue: Option<ideapot_application::ConnectorIssue>,
) {
    use ideapot_application::IdPort as _;
    let grant = ideapot_application::testkit::connector_stub::seed_connector_scope(
        f.store.as_ref(),
        f.store.as_ref(),
        f.topic,
        "fake-docs",
        "http://connector-fake:8090",
        "/",
    )
    .await;
    let reference = |n: u128| ContentRef {
        content_id: id(material * 16 + n),
        version: 1,
    };
    let fetched = issue.is_none();
    let body = if fetched { "Fetched text" } else { "" };
    let event = DomainEvent::MaterialRegistered(ideapot_application::MaterialRegistered {
        schema_version: 1,
        material_id: id(material),
        topic_id: f.topic,
        title: reference(1),
        body: reference(2),
        original_location: Some(reference(3)),
        source_revision: fetched.then(|| reference(4)),
        authored_at_micros: None,
        audience: ideapot_application::MaterialAudience::Registrant,
        registered_by: id(A),
        attachment: None,
        offline: None,
        connector: Some(ideapot_application::ConnectorSource {
            kind: ideapot_application::ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: reference(5),
            boundary: ideapot_application::SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: fetched.then_some(ideapot_application::ConnectorVersion::ETag),
            format: fetched.then_some(ideapot_application::OnlineFormat::Markdown),
            body_sha256: fetched.then(|| ideapot_application::ContentDigest::of(body.as_bytes())),
            issue,
            revision: None,
            grant: Some(grant),
            git: None,
            conversation: None,
        }),
    });
    let mut texts = vec![
        (reference(1), title),
        (reference(2), body),
        (reference(3), "http://connector-fake:8090/docs/tracer.md"),
        (reference(5), "Fake team docs"),
    ];
    if fetched {
        texts.push((reference(4), "\"v1\""));
    }
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ideapot_application::ExpectedStreamVersion {
                stream_id: id(material),
                version: 0,
            }],
            events: vec![RecordedDomainEvent {
                header: ideapot_kernel::hashchain::EventHeader {
                    schema_version: 1,
                    event_id: f.ids.next_event_id(),
                    causation_id: id(0xdead),
                    correlation_id: id(0xdead),
                    actor: human(A).actor,
                    recorded_at: 1,
                    stream_id: id(material),
                    payload: ideapot_application::canonicalize(&event),
                },
                event,
            }],
            content_writes: texts
                .into_iter()
                .map(|(reference, body)| ideapot_application::ContentWrite {
                    reference,
                    body: body.into(),
                })
                .collect(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: ideapot_application::IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: id(A),
                    command_type: "Fixture".into(),
                    scope_marker: id(material).to_string(),
                    key: f.ids.next_uuid(),
                },
                request_digest: [0; 32],
                result_bytes: Vec::new(),
            },
        })
        .await
        .expect("online fixture event");
}

#[tokio::test]
async fn unconfirmed_online_material_is_not_a_concept_source() {
    let f = Fixture::new().await;
    f.register(A, "Shared notes", "Topic members").await;
    f.register(A, "A private notes", "Only me").await;
    commit_online(&f, 0x0E10, "Confirmed doc", None).await;
    let before = f.read(A).await;
    let mut titles = candidate_titles(&before);
    titles.sort_unstable();
    assert_eq!(
        titles,
        vec!["A private notes", "Confirmed doc", "Shared notes"]
    );

    // The registrant's fetch that failed: an unconfirmed online material.
    commit_online(
        &f,
        0x0E20,
        "Missing doc",
        Some(ideapot_application::ConnectorIssue::NotFound),
    )
    .await;
    let read = f.read(A).await;
    // Its registrant still has every other candidate, the confirmed online
    // one included, numbered and named exactly as before: the unconfirmed
    // material neither appears nor moves the set.
    assert_eq!(read.material_candidates, before.material_candidates);
    assert_eq!(read.candidate_snapshot, before.candidate_snapshot);
    assert_eq!(
        read.material_candidates
            .iter()
            .map(|candidate| candidate.handle)
            .collect::<Vec<_>>(),
        vec![1, 2, 3]
    );
    assert!(!candidate_titles(&read).contains(&"Missing doc"));
    assert!(!json(&read).contains("Missing doc"));

    // The number past the candidates, where it would sit, is the one fixed
    // unavailable; the confirmed online material is citable.
    let cite = |handle: u64| {
        let mut request = f.create_request("Account", "A billing entity");
        request.candidate_snapshot = read.candidate_snapshot;
        request.sources = vec![material(handle, 1)];
        request
    };
    assert_eq!(
        create_concept(&f.ports(), &human(A), cite(4))
            .await
            .map(|_| ()),
        Err(invalid(SOURCE_UNAVAILABLE))
    );
    create_concept(
        &f.ports(),
        &human(A),
        cite(handle_titled(&read, "Confirmed doc")),
    )
    .await
    .expect("the confirmed online material is a source");

    // A member who did not register it sees the shared material only.
    let other = f.read(B).await;
    assert_eq!(candidate_titles(&other), vec!["Shared notes"]);
    assert!(!json(&other).contains("Missing doc"));
    assert!(!json(&other).contains("Confirmed doc"));
}
