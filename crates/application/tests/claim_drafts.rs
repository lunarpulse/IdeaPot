// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The private AI claim draft against the in-memory ledger: the owner selects
//! exact material versions, the assembler frames every body (the first frame at
//! byte 0), the server maps each model citation to one exact UTF-8 byte range
//! of a pinned version, the draft is a private session output and never a
//! claim, every material the provider received (cited or not) is a recorded
//! dependency, and anything inaccessible, changed or ambiguous fails closed
//! before the provider or before the commit.
#![allow(clippy::unwrap_used, clippy::expect_used)]
use std::sync::{
    atomic::{AtomicU64, AtomicUsize, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::ports::ai_session::{
    ClaimDraftModelCitation, ClaimDraftModelProposal, CLAIM_DRAFT_SOURCE_FRAME_PREFIX,
};
use ideapot_application::{
    approve_data_processing, handle_membership, handle_open_topic, handle_workbench,
    open_ai_session, present_claim_drafts,
    services::{
        ai_impact::AiImpact,
        claim_drafts::{ClaimDraftOutput, ClaimDraftRequest},
        context_assembler::{CLAIM_DRAFT_ASSEMBLY_VERSION, CLAIM_DRAFT_INSTRUCTIONS},
    },
    suggest_claim_draft_with_progress,
    testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        recovery_memory::MemoryRecoveryRecord,
    },
    Actor, ActorKind, AiSessionCommandError as Error, AiSessionEvent, AiSessionModelPorts,
    AiSessionReadPort, AiSessionResult, AiSessionView, ApproveDataProcessing,
    CommandExecutionGuard, CommitBatch, CommitPort, CommitReceipt, ContentStorePort, DomainEvent,
    IdempotencyKey, MembershipAction, MembershipRequest, ModelAnswer, ModelError, ModelPort,
    ModelRequest, NoProgress, OpenTopicRequest, PartialPerspective, PortError, Principal,
    RecordingCommitPort, RecoveryRecordPort, SuggestClaimDraftRequest, Uuid, WorkbenchReadPort,
    WorkbenchSnapshot,
};
use ideapot_wire::{
    workbench::{WorkbenchActionWire, WorkbenchCommandWire},
    MaterialCitationWire, ProposalStatusWire,
};
use parking_lot::Mutex;

const OWNER: u128 = 1;
const REQUESTER: u128 = 2;
const OTHER: u128 = 3;

const MODEL: &str = "gpt-6-luna";
const BUDGET: u32 = 12_000;

/// Multibyte text first, so a byte offset differs from a character offset.
const PUBLIC_ONE: &str = "서울 지점은 1999년에 열렸다. Seoul branch opened. Seoul is large.";
const PUBLIC_TWO: &str = "Uncited material: warehouse closes at nine.";
const PRIVATE_OTHER: &str = "Other member private note: PRIVATE-OTHER-SENTINEL";
const PRIVATE_OWN: &str = "My private note: PRIVATE-OWN-SENTINEL";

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

/// The source bodies of a claim draft prompt, cut only by the framed byte
/// lengths; the first frame must start at byte 0.
fn frames(prompt: &str) -> Option<Vec<(u32, &str)>> {
    let mut rest = prompt;
    let mut sources = Vec::new();
    while let Some(after) = rest.strip_prefix(CLAIM_DRAFT_SOURCE_FRAME_PREFIX) {
        let (header, tail) = after.split_once('\n')?;
        let number = u32::try_from(sources.len() + 1).ok()?;
        let length: usize = header
            .strip_prefix(&format!("{number} ("))?
            .strip_suffix(" bytes):")?
            .parse()
            .ok()?;
        let body = tail.get(..length)?;
        rest = tail.get(length..)?.strip_prefix('\n')?;
        sources.push((number, body));
    }
    (!sources.is_empty()).then_some(sources)
}

enum Reply {
    /// Cite the one place `excerpt` occurs in a received source.
    Find(String),
    Raw(ClaimDraftModelProposal),
    Missing,
}

struct Recorder {
    requests: Mutex<Vec<ModelRequest>>,
    reply: Mutex<Reply>,
}

impl Recorder {
    fn calls(&self) -> usize {
        self.requests.lock().len()
    }
}

#[async_trait]
impl ModelPort for Recorder {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let claim_draft = match &*self.reply.lock() {
            Reply::Find(excerpt) => frames(&request.data).and_then(|sources| {
                sources
                    .into_iter()
                    .find(|(_, body)| body.contains(excerpt.as_str()))
                    .map(|(source, _)| ClaimDraftModelProposal {
                        body: format!("Synthetic claim: {excerpt}"),
                        citations: vec![ClaimDraftModelCitation {
                            source,
                            excerpt: excerpt.clone(),
                        }],
                    })
                    .or(Some(ClaimDraftModelProposal {
                        body: format!("Synthetic claim: {excerpt}"),
                        citations: vec![ClaimDraftModelCitation {
                            source: 1,
                            excerpt: excerpt.clone(),
                        }],
                    }))
            }),
            Reply::Raw(proposal) => Some(proposal.clone()),
            Reply::Missing => None,
        };
        self.requests.lock().push(request);
        Ok(ModelAnswer {
            evidence: vec!["LEAKED-EVIDENCE".into()],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 9,
            partial_perspective: PartialPerspective::default(),
            stale: Vec::new(),
            follow_up: None,
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
            claim_draft,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
        })
    }
}

struct Recording {
    store: Arc<MemoryCommitPort>,
    batches: Mutex<Vec<CommitBatch>>,
}

#[async_trait]
impl CommitPort for Recording {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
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
        self.store.lookup_idempotent(key, request_digest).await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        self.batches.lock().push(batch.clone());
        self.store.commit(batch).await
    }
}

/// Runs `action` as OWNER right before the `at`-th workbench read (1 = first
/// snapshot, 2 = the pre-call re-read, 3 = the post-call snapshot).
struct Racing<'a> {
    world: &'a World,
    at: usize,
    action: WorkbenchActionWire,
    reads: AtomicUsize,
}

fn withdraw(material: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::WithdrawMaterial {
        material_id: material,
        reason: "Source retracted".into(),
    }
}

fn request_deletion(material: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::RequestMaterialDeletion {
        material_id: material,
    }
}

#[async_trait]
impl WorkbenchReadPort for Racing<'_> {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        if self.reads.fetch_add(1, Ordering::SeqCst) + 1 == self.at {
            self.world.wb(OWNER, self.action.clone()).await;
        }
        self.world.store.workbench_snapshot(topic_id).await
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    commit: Recording,
    ids: FakeId,
    clock: Arc<FakeClock>,
    blobs: MemoryBlobStore,
    extraction: StubExtractionPort,
    model: Recorder,
    topic: Uuid,
    session: Uuid,
    one: Uuid,
    two: Uuid,
    other_private: Uuid,
    own_private: Uuid,
    commands: AtomicU64,
    /// Where deletion requests record their recovery effect.
    recorder: Arc<MemoryRecoveryRecord>,
}

impl World {
    async fn new(approved: bool) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for member in [OWNER, REQUESTER, OTHER] {
            store.set_handle(id(member), format!("member-handle-{member}-zq"));
        }
        let mut w = World {
            commit: Recording {
                store: store.clone(),
                batches: Mutex::new(Vec::new()),
            },
            store,
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(1_700_000_000_000)),
            blobs: MemoryBlobStore::new(),
            extraction: StubExtractionPort::new(),
            model: Recorder {
                requests: Mutex::new(Vec::new()),
                reply: Mutex::new(Reply::Find("Seoul branch".into())),
            },
            topic: Uuid::nil(),
            session: Uuid::nil(),
            one: Uuid::nil(),
            two: Uuid::nil(),
            other_private: Uuid::nil(),
            own_private: Uuid::nil(),
            commands: AtomicU64::new(0),
            recorder: Arc::new(MemoryRecoveryRecord::default()),
        };
        w.recorder.init(id(0x5001)).await.unwrap();
        w.topic = handle_open_topic(
            w.store.as_ref(),
            &w.ids,
            w.clock.as_ref(),
            &human(OWNER),
            OpenTopicRequest {
                command_id: w.command(),
                title: "TOPIC-TITLE-SENTINEL".into(),
                purpose: "TOPIC-PURPOSE-SENTINEL".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        for member in [REQUESTER, OTHER] {
            handle_membership(
                w.store.as_ref(),
                w.store.clone(),
                &w.ids,
                w.clock.as_ref(),
                &human(OWNER),
                MembershipRequest {
                    command_id: w.command(),
                    topic_id: w.topic,
                    member_id: id(member),
                    action: MembershipAction::Admit,
                },
            )
            .await
            .expect("admit");
        }
        w.one = w.register(OWNER, "one", PUBLIC_ONE, "Topic members").await;
        w.two = w.register(OWNER, "two", PUBLIC_TWO, "Topic members").await;
        w.other_private = w.register(OTHER, "other", PRIVATE_OTHER, "Only me").await;
        w.own_private = w.register(REQUESTER, "own", PRIVATE_OWN, "Only me").await;
        if approved {
            approve_data_processing(
                w.store.as_ref(),
                &w.ids,
                w.clock.as_ref(),
                &human(OWNER),
                ApproveDataProcessing {
                    provider: "openai".into(),
                    model_id: MODEL.into(),
                    purpose: "demo".into(),
                    store_responses: false,
                    hosted_tools: vec![],
                    approver_id: id(OWNER),
                    criteria: Default::default(),
                    approved_topic_ids: vec![w.topic],
                },
                w.command(),
            )
            .await
            .expect("approval");
        }
        w.session = open_ai_session(
            w.store.as_ref(),
            w.store.as_ref(),
            &w.ids,
            w.clock.as_ref(),
            &human(REQUESTER),
            w.topic,
            Some(3),
        )
        .await
        .expect("session")
        .session_id;
        w
    }

    fn command(&self) -> Uuid {
        Uuid::from_u128(0xC0DE_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn wb(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: &RecordingCommitPort::new(self.store.clone(), self.recorder.clone()),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &self.blobs,
                content_store: self.store.as_ref(),
                extraction: &self.extraction,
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

    async fn register(&self, who: u128, name: &str, body: &str, audience: &str) -> Uuid {
        self.wb(
            who,
            WorkbenchActionWire::RegisterMaterial {
                filename: format!("{name}.md"),
                title: format!("Title {name}"),
                body: body.into(),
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

    async fn revise(&self, material: Uuid, version: u64, body: &str) {
        self.wb(
            OWNER,
            WorkbenchActionWire::ReviseMaterial {
                material_id: material,
                version,
                filename: "revised.md".into(),
                body: body.into(),
                reason: "New figures".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await;
    }

    fn pins(&self, materials: &[Uuid]) -> Vec<MaterialCitationWire> {
        materials
            .iter()
            .map(|material| MaterialCitationWire {
                material_id: *material,
                version: 1,
            })
            .collect()
    }

    fn ports<'a>(&'a self, workbench: &'a dyn WorkbenchReadPort) -> AiSessionModelPorts<'a> {
        AiSessionModelPorts {
            commit: &self.commit,
            reader: self.store.as_ref(),
            workbench,
            content: self.store.as_ref(),
            model: &self.model,
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }

    async fn draft_with(
        &self,
        command: Uuid,
        materials: Vec<MaterialCitationWire>,
        budget: Option<u32>,
        workbench: &dyn WorkbenchReadPort,
    ) -> Result<AiSessionResult, Error> {
        self.draft_in(
            ideapot_application::AnswerLanguage::English,
            command,
            materials,
            budget,
            workbench,
        )
        .await
    }

    async fn draft_in(
        &self,
        answer_language: ideapot_application::AnswerLanguage,
        command: Uuid,
        materials: Vec<MaterialCitationWire>,
        budget: Option<u32>,
        workbench: &dyn WorkbenchReadPort,
    ) -> Result<AiSessionResult, Error> {
        suggest_claim_draft_with_progress(
            &self.ports(workbench),
            &human(REQUESTER),
            SuggestClaimDraftRequest {
                answer_language,
                session_id: self.session,
                command_id: command,
                materials,
                model_id: MODEL,
                input_budget: budget,
            },
            &NoProgress,
        )
        .await
    }

    async fn draft(&self, materials: &[Uuid]) -> Result<AiSessionResult, Error> {
        self.draft_with(
            self.command(),
            self.pins(materials),
            Some(BUDGET),
            self.store.as_ref(),
        )
        .await
    }

    async fn view(&self) -> AiSessionView {
        self.store
            .session_content(self.session)
            .await
            .unwrap()
            .expect("session")
    }

    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .expect("topic")
    }

    async fn present(&self) -> Vec<ideapot_wire::ClaimDraftProposalWire> {
        let view = self.view().await;
        let snapshot = self.snapshot().await;
        let impact = AiImpact::evaluate(id(REQUESTER), &snapshot, &view);
        present_claim_drafts(id(REQUESTER), &snapshot, &view, &impact).expect("present")
    }

    async fn stored_body(&self, material: Uuid) -> String {
        let reference = self
            .store
            .events()
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::MaterialRegistered(event) if event.material_id == material => {
                    Some(event.body)
                }
                _ => None,
            })
            .expect("material");
        self.store.get(&reference).await.unwrap().expect("body")
    }

    fn untouched(&self) {
        assert_eq!(self.model.calls(), 0, "no provider call");
        assert!(self.commit.batches.lock().is_empty(), "no commit");
    }

    async fn debited(&self) -> u32 {
        self.view().await.state.questions_used
    }
}

#[tokio::test]
async fn a_valid_draft_is_private_exactly_located_and_records_every_received_pin() {
    let w = World::new(true).await;
    w.draft(&[w.one, w.two]).await.expect("draft");

    // The provider saw both frames as data, the first at byte 0, and nothing
    // else; the assembler's instruction travels in the instructions.
    let request = w.model.requests.lock()[0].clone();
    assert_eq!(request.purpose, "claim-draft-proposal");
    assert!(request.data.starts_with(CLAIM_DRAFT_SOURCE_FRAME_PREFIX));
    assert_eq!(
        request.instructions,
        format!(
            "{CLAIM_DRAFT_INSTRUCTIONS}\n{}\n",
            ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_EN
        )
    );
    assert!(!request.data.contains(CLAIM_DRAFT_INSTRUCTIONS));
    let framed: usize = frames(&request.data)
        .expect("frames")
        .iter()
        .map(|(_, body)| body.len())
        .sum();
    assert!(request.data.len() >= framed);
    assert!(!request.data.contains("TOPIC-TITLE-SENTINEL"));
    assert!(!request.data.contains(PRIVATE_OTHER));
    assert!(!request.data.contains(PRIVATE_OWN));
    assert_eq!(frames(&request.data).expect("frames").len(), 2);

    let batches = w.commit.batches.lock().clone();
    assert_eq!(batches.len(), 2, "admission, then output");
    assert!(batches[0].events.iter().any(|recorded| matches!(
        recorded.event,
        DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
    )));
    assert!(batches[0]
        .topic_guard
        .as_ref()
        .unwrap()
        .approval_position
        .is_some());
    let batch = &batches[1];
    // The output is atomically guarded by the approval too.
    assert!(batch
        .topic_guard
        .as_ref()
        .unwrap()
        .approval_position
        .is_some());
    assert!(batch.events.iter().any(|recorded| matches!(
        recorded.event,
        DomainEvent::AiSession(AiSessionEvent::ModelCallOutputRecorded { .. })
    )));
    // Both selected material streams and the session are version-guarded, the
    // uncited one too.
    let guarded: Vec<Uuid> = batch
        .expected_versions
        .iter()
        .map(|expected| expected.stream_id)
        .collect();
    for stream in [w.one, w.two, w.session, w.topic] {
        assert!(guarded.contains(&stream), "{stream} is guarded");
    }
    assert!(!guarded.contains(&w.other_private));
    let purposes: Vec<_> = batch
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::AiSession(AiSessionEvent::EvidenceUsed {
                purpose,
                assembly_version,
                used_content,
                ..
            }) => Some((
                purpose.clone(),
                assembly_version.clone(),
                used_content.len(),
            )),
            _ => None,
        })
        .collect();
    assert_eq!(
        purposes,
        vec![(
            "claim-draft-proposal".to_owned(),
            CLAIM_DRAFT_ASSEMBLY_VERSION.to_owned(),
            2
        )]
    );
    // The exact recording event of every received pin, the uncited one too,
    // and no other material's.
    let recorded_event = |material: Uuid| {
        w.store
            .events()
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::MaterialRegistered(event) if event.material_id == material => {
                    Some(recorded.header.event_id)
                }
                _ => None,
            })
            .expect("registration event")
    };
    let mut used_events: Vec<_> = batch
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::AiSession(AiSessionEvent::EvidenceUsed { used_event_ids, .. }) => {
                Some(used_event_ids.clone())
            }
            _ => None,
        })
        .flatten()
        .collect();
    used_events.sort();
    let mut expected_events = vec![recorded_event(w.one), recorded_event(w.two)];
    expected_events.sort();
    assert_eq!(used_events, expected_events);
    assert!(!used_events.contains(&recorded_event(w.other_private)));
    assert!(!used_events.contains(&recorded_event(w.own_private)));
    // No claim or other human record is created.
    assert!(!w
        .store
        .events()
        .iter()
        .any(|recorded| matches!(recorded.event, DomainEvent::ClaimRecorded(_))));

    // The draft is split off the Q&A turns and debits once.
    let view = w.view().await;
    assert!(view.turns.is_empty());
    assert_eq!(view.claim_drafts.len(), 1);
    assert_eq!(view.state.questions_used, 1);

    let turn = &view.claim_drafts[0];
    let stored_request: ClaimDraftRequest = serde_json::from_str(&turn.question).unwrap();
    let mut expected_pins = [w.one, w.two];
    expected_pins.sort();
    assert_eq!(
        stored_request
            .materials
            .iter()
            .map(|pin| (pin.material_id, pin.version))
            .collect::<Vec<_>>(),
        expected_pins.iter().map(|m| (*m, 1)).collect::<Vec<_>>()
    );
    let output: ClaimDraftOutput = serde_json::from_str(&turn.answer).unwrap();
    assert_eq!(output.inputs, stored_request.materials);
    assert_eq!(output.body, "Synthetic claim: Seoul branch");
    assert_eq!(output.citations.len(), 1);
    assert!(!turn.answer.contains("LEAKED-EVIDENCE"));

    // The byte range is in the exact stored version of the cited material.
    let citation = &output.citations[0];
    assert_eq!(citation.material_id, w.one);
    assert_eq!(citation.version, 1);
    let body = w.stored_body(w.one).await;
    let (start, end) = (citation.start_byte as usize, citation.end_byte as usize);
    assert_eq!(&body.as_bytes()[start..end], b"Seoul branch");
    assert_ne!(start, body.chars().take_while(|c| *c != 'S').count());
    assert_eq!(citation.excerpt, "Seoul branch");

    // The viewer sees text, positions and both inputs; nothing else is shared.
    let drafts = w.present().await;
    assert_eq!(drafts.len(), 1);
    let draft = &drafts[0];
    assert_eq!(draft.status, ProposalStatusWire::Current);
    assert_eq!(draft.text.as_deref(), Some("Synthetic claim: Seoul branch"));
    assert_eq!(draft.inputs_used, 2);
    assert!(draft.topic_recordable);
    assert_eq!(draft.citations.len(), 1);
    assert_eq!(draft.citations[0].start_byte, citation.start_byte);
    assert!(draft.perspective_omissions.is_some());
    // Nobody else reads it.
    let snapshot = w.snapshot().await;
    let impact = AiImpact::evaluate(id(OTHER), &snapshot, &view);
    assert!(present_claim_drafts(id(OTHER), &snapshot, &view, &impact)
        .unwrap()
        .is_empty());
}

#[tokio::test]
async fn a_retry_replays_the_receipt_without_a_second_call_or_debit() {
    let w = World::new(true).await;
    let command = w.command();
    let pins = w.pins(&[w.two, w.one]);
    w.draft_with(command, pins.clone(), Some(BUDGET), w.store.as_ref())
        .await
        .expect("draft");
    // Selection order never matters; the same command replays.
    let reversed: Vec<_> = pins.into_iter().rev().collect();
    w.draft_with(command, reversed, Some(BUDGET), w.store.as_ref())
        .await
        .expect("replay");
    assert_eq!(w.model.calls(), 1);
    assert_eq!(w.commit.batches.lock().len(), 2);
    assert_eq!(w.debited().await, 1);
    // Another selection under the same command conflicts.
    let other = w.draft_with(command, w.pins(&[w.one]), Some(BUDGET), w.store.as_ref());
    assert!(other.await.is_err());
    assert_eq!(w.model.calls(), 1);
}

#[tokio::test]
async fn bad_model_references_keep_the_one_debit_and_write_no_output() {
    let proposal = |body: &str, source: u32, excerpt: &str| {
        Reply::Raw(ClaimDraftModelProposal {
            body: body.into(),
            citations: vec![ClaimDraftModelCitation {
                source,
                excerpt: excerpt.into(),
            }],
        })
    };
    let cases = [
        ("missing proposal", Reply::Missing),
        // Present twice in the first source ("Seoul").
        ("ambiguous", Reply::Find("Seoul".into())),
        // Only in a material that was never selected.
        ("unselected", Reply::Find("PRIVATE-OTHER-SENTINEL".into())),
        ("empty excerpt", proposal("claim", 1, "")),
        ("unknown ordinal", proposal("claim", 3, "Seoul branch")),
        ("ordinal zero", proposal("claim", 0, "Seoul branch")),
        ("blank body", proposal("   ", 1, "Seoul branch")),
        (
            "control character",
            proposal("claim\u{7}", 1, "Seoul branch"),
        ),
        (
            "no citation",
            Reply::Raw(ClaimDraftModelProposal {
                body: "claim".into(),
                citations: Vec::new(),
            }),
        ),
    ];
    for (name, reply) in cases {
        // A fresh session each: every case spends one of its three slots.
        let w = World::new(true).await;
        *w.model.reply.lock() = reply;
        // Only the first material: ordinal 2 does not exist either way.
        let result = w.draft(&[w.one]).await;
        assert_eq!(result, Err(Error::CallUnavailable), "{name}");
        assert_eq!(w.model.calls(), 1, "{name}");
        assert_eq!(w.debited().await, 1, "{name}");
        assert_eq!(w.commit.batches.lock().len(), 1, "{name}: admission only");
        assert!(w.view().await.claim_drafts.is_empty(), "{name}");
    }
}

#[tokio::test]
async fn a_citation_naming_the_other_source_is_matched_only_in_that_source() {
    let w = World::new(true).await;
    // "warehouse closes" exists only in the second material; naming the first
    // frame with it must not be rescued by the second.
    *w.model.reply.lock() = Reply::Raw(ClaimDraftModelProposal {
        body: "claim".into(),
        citations: vec![ClaimDraftModelCitation {
            source: 1,
            excerpt: "warehouse closes".into(),
        }],
    });
    let mut both = vec![w.one, w.two];
    both.sort();
    let first_is_two = both[0] == w.two;
    let result = w.draft(&both).await;
    if first_is_two {
        assert!(result.is_ok(), "frame 1 is the warehouse material");
    } else {
        assert_eq!(result, Err(Error::CallUnavailable));
        assert!(w.view().await.claim_drafts.is_empty());
    }
    assert_eq!(w.debited().await, 1);
}

#[tokio::test]
async fn the_selection_is_refused_whole_before_the_provider() {
    let w = World::new(true).await;
    // Too small for even one frame.
    let result = w
        .draft_with(w.command(), w.pins(&[w.one]), Some(20), w.store.as_ref())
        .await;
    assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
    // Fits one body but not both: neither is sent in part.
    let one_frame = PUBLIC_ONE.chars().count() as u32 + 40;
    let result = w
        .draft_with(
            w.command(),
            w.pins(&[w.one, w.two]),
            Some(one_frame),
            w.store.as_ref(),
        )
        .await;
    assert!(matches!(result, Err(Error::Invalid(_))), "{result:?}");
    // No budget at all, no selection, a duplicate and a zero version.
    for (materials, budget) in [
        (w.pins(&[w.one]), None),
        (Vec::new(), Some(BUDGET)),
        (w.pins(&[w.one, w.one]), Some(BUDGET)),
        (
            vec![MaterialCitationWire {
                material_id: w.one,
                version: 0,
            }],
            Some(BUDGET),
        ),
    ] {
        assert!(w
            .draft_with(w.command(), materials, budget, w.store.as_ref())
            .await
            .is_err());
    }
    w.untouched();
    assert_eq!(w.debited().await, 0);
}

#[tokio::test]
async fn forged_inaccessible_or_changed_selections_never_reach_the_provider() {
    let w = World::new(true).await;
    // Another member's private material and an unknown id look the same.
    let private = w.draft(&[w.one, w.other_private]).await;
    let unknown = w.draft(&[w.one, id(0xDEAD)]).await;
    assert_eq!(private, Err(Error::NotFound));
    assert_eq!(unknown, Err(Error::NotFound));
    // A wrong version is stale, not silently upgraded.
    let stale = w
        .draft_with(
            w.command(),
            vec![MaterialCitationWire {
                material_id: w.one,
                version: 2,
            }],
            Some(BUDGET),
            w.store.as_ref(),
        )
        .await;
    assert_eq!(stale, Err(Error::Conflict));
    // A withdrawn material is unusable.
    w.wb(
        OWNER,
        WorkbenchActionWire::WithdrawMaterial {
            material_id: w.two,
            reason: "Retracted".into(),
        },
    )
    .await;
    assert_eq!(w.draft(&[w.one, w.two]).await, Err(Error::Denied));
    // A non-owner, a non-person and a foreign session fail before any read of
    // the selection.
    let foreign = suggest_claim_draft_with_progress(
        &w.ports(w.store.as_ref()),
        &human(OTHER),
        SuggestClaimDraftRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: w.session,
            command_id: w.command(),
            materials: w.pins(&[w.one]),
            model_id: MODEL,
            input_budget: Some(BUDGET),
        },
        &NoProgress,
    )
    .await;
    assert_eq!(foreign, Err(Error::NotFound));
    let system = suggest_claim_draft_with_progress(
        &w.ports(w.store.as_ref()),
        &Principal {
            actor: Actor {
                kind: ActorKind::System,
                id: id(REQUESTER).to_string(),
            },
        },
        SuggestClaimDraftRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: w.session,
            command_id: w.command(),
            materials: w.pins(&[w.one]),
            model_id: MODEL,
            input_budget: Some(BUDGET),
        },
        &NoProgress,
    )
    .await;
    assert!(matches!(system, Err(Error::Invalid(_))));
    w.untouched();
    assert_eq!(w.debited().await, 0);
}

#[tokio::test]
async fn processing_must_be_approved_before_anything_is_sent() {
    let w = World::new(false).await;
    assert_eq!(w.draft(&[w.one]).await, Err(Error::Denied));
    w.untouched();
}

#[tokio::test]
async fn a_private_source_gives_a_private_draft_that_is_not_topic_recordable() {
    let w = World::new(true).await;
    *w.model.reply.lock() = Reply::Find("PRIVATE-OWN-SENTINEL".into());
    w.draft(&[w.own_private]).await.expect("owner's own source");
    let drafts = w.present().await;
    assert_eq!(drafts.len(), 1);
    assert_eq!(drafts[0].status, ProposalStatusWire::Current);
    assert!(drafts[0].text.is_some());
    assert!(!drafts[0].topic_recordable);

    // A topic-wide citation cannot hide a private uncited input.
    *w.model.reply.lock() = Reply::Find("Seoul branch".into());
    w.draft(&[w.one, w.own_private]).await.expect("mixed");
    let drafts = w.present().await;
    assert_eq!(drafts.len(), 2);
    assert!(!drafts[1].topic_recordable);
    assert_eq!(drafts[1].inputs_used, 2);
}

#[tokio::test]
async fn a_later_revision_of_any_input_even_an_uncited_one_stales_the_draft() {
    let w = World::new(true).await;
    w.draft(&[w.one, w.two]).await.expect("draft");
    assert_eq!(w.present().await[0].status, ProposalStatusWire::Current);
    w.revise(w.two, 1, "Revised: warehouse closes at ten.")
        .await;
    let drafts = w.present().await;
    assert_eq!(drafts[0].status, ProposalStatusWire::Stale);
    // History stays safe to read.
    assert!(drafts[0].text.is_some());
}

#[tokio::test]
async fn a_revoked_input_clears_every_protected_field_before_serialization() {
    for revoked_is_cited in [true, false] {
        let w = World::new(true).await;
        w.draft(&[w.one, w.two]).await.expect("draft");
        let revoked = if revoked_is_cited { w.one } else { w.two };
        w.wb(
            OWNER,
            WorkbenchActionWire::WithdrawMaterial {
                material_id: revoked,
                reason: "Source retracted".into(),
            },
        )
        .await;
        let drafts = w.present().await;
        assert_eq!(drafts.len(), 1);
        let draft = &drafts[0];
        assert_eq!(draft.status, ProposalStatusWire::Revoked);
        assert!(draft.text.is_none());
        assert!(draft.citations.is_empty());
        assert_eq!(draft.inputs_used, 0);
        assert!(draft.perspective_omissions.is_none());
        assert!(!draft.topic_recordable);
        let json = serde_json::to_string(draft).unwrap();
        for protected in [
            "Seoul",
            "Synthetic claim",
            &w.one.to_string(),
            &w.two.to_string(),
        ] {
            assert!(!json.contains(protected), "{protected} leaked in {json}");
        }
    }
}

#[tokio::test]
async fn losing_a_source_between_the_checks_stops_the_call_or_the_commit() {
    // Before dispatch: the pre-call re-read sees the withdrawal.
    let w = World::new(true).await;
    let hook = Racing {
        world: &w,
        at: 2,
        action: withdraw(w.two),
        reads: AtomicUsize::new(0),
    };
    let result = w
        .draft_with(w.command(), w.pins(&[w.one, w.two]), Some(BUDGET), &hook)
        .await;
    assert_eq!(result, Err(Error::Conflict));
    w.untouched();
    assert_eq!(w.debited().await, 0);

    // After dispatch: the post-call snapshot sees it, so nothing is recorded
    // and the admitted call keeps its one debit.
    let w = World::new(true).await;
    let hook = Racing {
        world: &w,
        at: 3,
        action: withdraw(w.two),
        reads: AtomicUsize::new(0),
    };
    let result = w
        .draft_with(w.command(), w.pins(&[w.one, w.two]), Some(BUDGET), &hook)
        .await;
    assert_eq!(result, Err(Error::CallConflict));
    assert_eq!(w.model.calls(), 1);
    assert_eq!(w.commit.batches.lock().len(), 1, "the admission only");
    assert_eq!(w.debited().await, 1);
    assert!(w.view().await.claim_drafts.is_empty());
}

#[tokio::test]
async fn the_last_slot_records_its_output_without_a_second_debit_and_replays_free() {
    let w = World::new(true).await;
    let mut commands = Vec::new();
    for expected_remaining in [2, 1, 0] {
        let command = w.command();
        let result = w
            .draft_with(command, w.pins(&[w.one]), Some(BUDGET), w.store.as_ref())
            .await
            .expect("draft");
        assert_eq!(result.remaining, expected_remaining);
        commands.push(command);
    }
    assert_eq!(w.debited().await, 3);
    assert_eq!(w.view().await.claim_drafts.len(), 3);
    // Exact retry after the output spends nothing, even when exhausted.
    let replay = w
        .draft_with(
            commands[2],
            w.pins(&[w.one]),
            Some(BUDGET),
            w.store.as_ref(),
        )
        .await
        .expect("replay");
    assert_eq!(replay.remaining, 0);
    // A new command is a preflight refusal, free and never dispatched.
    let refused = w.draft(&[w.one]).await;
    assert_eq!(refused, Err(Error::BudgetExhausted));
    assert_eq!(w.model.calls(), 3);
    assert_eq!(w.debited().await, 3);
}

#[tokio::test]
async fn only_one_concurrent_request_takes_the_last_slot() {
    let w = World::new(true).await;
    for _ in 0..2 {
        w.draft(&[w.one]).await.expect("draft");
    }
    let first = [w.one];
    let second = [w.two];
    let (first, second) = tokio::join!(w.draft(&first), w.draft(&second));
    let results = [first, second];
    assert_eq!(
        results.iter().filter(|r| r.is_ok()).count(),
        1,
        "{results:?}"
    );
    assert!(results
        .iter()
        .any(|r| matches!(r, Err(Error::Conflict) | Err(Error::BudgetExhausted))));
    assert_eq!(w.model.calls(), 3);
    assert_eq!(w.debited().await, 3);
}

#[tokio::test]
async fn an_exact_retry_of_a_started_call_without_output_never_dispatches_again() {
    let w = World::new(true).await;
    *w.model.reply.lock() = Reply::Missing;
    let command = w.command();
    let first = w
        .draft_with(command, w.pins(&[w.one]), Some(BUDGET), w.store.as_ref())
        .await;
    assert_eq!(first, Err(Error::CallUnavailable));
    let retry = w
        .draft_with(command, w.pins(&[w.one]), Some(BUDGET), w.store.as_ref())
        .await;
    assert_eq!(retry, Err(Error::CallInterrupted));
    assert_eq!(w.model.calls(), 1);
    assert_eq!(w.debited().await, 1);
}

#[tokio::test]
async fn a_revoked_session_owner_cannot_present_or_commit() {
    let w = World::new(true).await;
    w.draft(&[w.one]).await.expect("draft");
    // Removal of the requester from the topic revokes every pinned source.
    handle_membership(
        w.store.as_ref(),
        w.store.clone(),
        &w.ids,
        w.clock.as_ref(),
        &human(OWNER),
        MembershipRequest {
            command_id: w.command(),
            topic_id: w.topic,
            member_id: id(REQUESTER),
            action: MembershipAction::Remove,
        },
    )
    .await
    .expect("remove");
    let drafts = w.present().await;
    assert!(drafts
        .iter()
        .all(|draft| draft.status == ProposalStatusWire::Revoked && draft.text.is_none()));
    assert_eq!(
        w.draft(&[w.one]).await,
        Err(Error::NotFound),
        "a removed member cannot generate"
    );
}

/// REQUESTER's claim citing REQUESTER's page (a fetched web page when
/// `connector`, else an ordinary shared file), and OTHER's claim disputing
/// it. Returns the page or file.
async fn world_with_cited_page(connector: bool) -> (World, Uuid) {
    let w = World::new(true).await;
    let page = if connector {
        let page = id(960);
        ideapot_application::testkit::connector_stub::seed_connector_material(
            w.store.as_ref(),
            w.store.as_ref(),
            w.topic,
            page,
            id(REQUESTER),
            "CONNECTOR-TITLE",
            "CONNECTOR-BODY",
        )
        .await;
        page
    } else {
        w.register(
            REQUESTER,
            "cited",
            "CONNECTOR-BODY Seoul branch",
            "Topic members",
        )
        .await
    };
    let record =
        |body: &str, evidence: Vec<MaterialCitationWire>| WorkbenchActionWire::RecordClaim {
            body: body.into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence,
            condition: None,
            scope: None,
            review_result: None,
            interprets: Vec::new(),
        };
    let cited = w
        .wb(REQUESTER, record("CITING-CLAIM-BODY", w.pins(&[page])))
        .await;
    let opposing = w.wb(OTHER, record("OPPOSING-CLAIM-BODY", Vec::new())).await;
    w.wb(
        OTHER,
        WorkbenchActionWire::RelateClaim {
            claim_id: opposing,
            related_claim_id: cited,
            kind: "Disputes".into(),
        },
    )
    .await;
    (w, page)
}

#[tokio::test]
async fn a_connector_material_is_never_a_draft_source_and_its_citing_records_are_only_counted() {
    let (w, page) = world_with_cited_page(true).await;
    // Pinning the page is refused before anything is sent or written.
    assert_eq!(w.draft(&[page]).await, Err(Error::Denied));
    w.untouched();
    // A draft from an ordinary material still goes; the page, the claim that
    // cites it and the dispute against it are not in what the provider got.
    w.draft(&[w.one]).await.expect("draft");
    let request = w.model.requests.lock()[0].clone();
    let sent = format!("{}\n{}", request.instructions, request.data);
    for absent in [
        "CONNECTOR-BODY",
        "CONNECTOR-TITLE",
        "CITING-CLAIM-BODY",
        "OPPOSING-CLAIM-BODY",
        "에 반론한다",
    ] {
        assert!(!sent.contains(absent), "{absent}");
    }
    assert_eq!(frames(&request.data).expect("frames").len(), 1);
    // The records the proposal did not reflect are counted, never shown: the
    // withheld claim and dispute are among them.
    let drafts = w.present().await;
    assert_eq!(
        drafts[0].perspective_omissions,
        Some(ideapot_wire::PerspectiveOmissionsWire {
            unresolved_dissent: 1,
            condition: 0,
            uncertainty: 2,
            objection: 0,
        })
    );
}

#[tokio::test]
async fn the_same_draft_from_a_file_material_is_unchanged() {
    let (w, cited) = world_with_cited_page(false).await;
    w.draft(&[cited]).await.expect("draft from the cited file");
    let request = w.model.requests.lock()[0].clone();
    let sent = frames(&request.data).expect("frames");
    assert_eq!(sent.len(), 1);
    assert_eq!(
        sent[0].1, "CONNECTOR-BODY Seoul branch",
        "the file's body is included"
    );
    assert!(!request.data.contains("CITING-CLAIM-BODY"));
    let drafts = w.present().await;
    assert_eq!(
        drafts[0].perspective_omissions,
        Some(ideapot_wire::PerspectiveOmissionsWire {
            unresolved_dissent: 1,
            condition: 0,
            uncertainty: 2,
            objection: 0,
        })
    );
}

#[tokio::test]
async fn a_deletion_request_during_the_draft_wins_before_or_after_the_model_call() {
    // Before dispatch: the pre-call re-read sees the request.
    let w = World::new(true).await;
    let hook = Racing {
        world: &w,
        at: 2,
        action: request_deletion(w.two),
        reads: AtomicUsize::new(0),
    };
    let result = w
        .draft_with(w.command(), w.pins(&[w.one, w.two]), Some(BUDGET), &hook)
        .await;
    assert_eq!(result, Err(Error::Conflict));
    w.untouched();
    assert_eq!(w.debited().await, 0);

    // After dispatch: the post-call snapshot sees it, so no draft is recorded
    // and the admitted call keeps its one debit.
    let w = World::new(true).await;
    let hook = Racing {
        world: &w,
        at: 3,
        action: request_deletion(w.two),
        reads: AtomicUsize::new(0),
    };
    let result = w
        .draft_with(w.command(), w.pins(&[w.one, w.two]), Some(BUDGET), &hook)
        .await;
    assert_eq!(result, Err(Error::CallConflict));
    assert_eq!(w.model.calls(), 1);
    assert_eq!(w.commit.batches.lock().len(), 1, "the admission only");
    assert_eq!(w.debited().await, 1);
    assert!(w.view().await.claim_drafts.is_empty());
}

#[tokio::test]
async fn replaying_a_draft_after_a_deletion_request_returns_no_text() {
    let w = World::new(true).await;
    let command = w.command();
    let pins = w.pins(&[w.one]);
    let first = w
        .draft_with(command, pins.clone(), Some(BUDGET), w.store.as_ref())
        .await
        .expect("draft");
    assert_eq!(first.answer, None, "a receipt keeps no draft text");
    w.wb(OWNER, request_deletion(w.one)).await;
    let replay = w
        .draft_with(command, pins, Some(BUDGET), w.store.as_ref())
        .await
        .expect("the same command still replays");
    assert_eq!(replay.answer, None, "the replay carries no draft text");
    let view = w.view().await;
    let impact = AiImpact::evaluate(id(REQUESTER), &w.snapshot().await, &view);
    assert!(
        impact.withholds(view.claim_drafts[0].answer_ref.content_id),
        "the stored draft reads withheld"
    );
    assert_eq!(w.model.calls(), 1, "no second call");
    assert_eq!(w.debited().await, 1, "no second debit");
}

#[tokio::test]
async fn a_draft_names_the_screen_language_once_and_a_replay_ignores_a_switch() {
    use ideapot_application::AnswerLanguage;
    let w = World::new(true).await;
    let pins = w.pins(&[w.two, w.one]);
    let command = w.command();
    let first = w
        .draft_in(
            AnswerLanguage::English,
            command,
            pins.clone(),
            Some(BUDGET),
            w.store.as_ref(),
        )
        .await
        .expect("English draft");
    w.draft_in(
        AnswerLanguage::Korean,
        w.command(),
        pins.clone(),
        Some(BUDGET),
        w.store.as_ref(),
    )
    .await
    .expect("Korean draft");
    let replayed = w
        .draft_in(
            AnswerLanguage::Korean,
            command,
            pins,
            Some(BUDGET),
            w.store.as_ref(),
        )
        .await
        .expect("replay after a switch");
    assert_eq!(replayed, first);
    let requests = w.model.requests.lock().clone();
    assert_eq!(requests.len(), 2);
    let count = |text: &str, sentence: &str| text.matches(sentence).count();
    for (request, en, ko) in [(&requests[0], 1, 0), (&requests[1], 0, 1)] {
        assert_eq!(
            count(
                &request.instructions,
                ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_EN
            ),
            en
        );
        assert_eq!(
            count(
                &request.instructions,
                ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_KO
            ),
            ko
        );
    }
    assert_eq!(requests[0].data, requests[1].data);
}
