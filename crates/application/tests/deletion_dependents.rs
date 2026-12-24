// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The copies a deletion request makes unreadable: AI answers and summaries
//! whose recorded inputs carry the original's text, and the outputs made from
//! those. What is withheld, what is listed for removal, what other members
//! see of it (nothing), and what no later generation, share or race brings
//! back.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use ideapot_application::services::ai_impact::AiImpact;
use ideapot_application::services::automatic_questions::{
    answer_automatic_question_with_progress, start_automatic_questions_with_progress,
    AnswerAutomaticQuestionRequest, AutomaticQuestionPorts, StartAutomaticQuestionsRequest,
};
use ideapot_application::services::sharing_policy::{
    designate_sharing_admin, SharingPolicyCommandPorts,
};
use ideapot_application::testkit::{
    blob_memory::MemoryBlobStore,
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    extraction_stub::StubExtractionPort,
    recovery_memory::MemoryRecoveryRecord,
};
use ideapot_application::*;
use ideapot_wire::agreement::{AgreementActionWire, AgreementCommandWire};
use ideapot_wire::sharing::{ShareSelectionWire, SharingPreviewRequestWire};
use ideapot_wire::workbench::*;
use ideapot_wire::AiStaleReasonWire;
use ideapot_wire::MessageCodeWire;
use ideapot_wire::{JobKindWire, ProgressStageWire};
use std::collections::BTreeSet;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::sync::Arc;

use deletion_common::contents::reference;
use deletion_common::ids::id;
use deletion_common::people::person;

mod deletion_common {
    pub mod contents;
    pub mod ids;
    pub mod people;
}

const OWNER: u128 = 1;
const MEMBER: u128 = 2;
const ADMIN: u128 = 3;

fn delete(material: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::RequestMaterialDeletion {
        material_id: material,
    }
}

/// A stored model answer with one line of text, so a withheld read is
/// distinguishable from a stored one.
fn answer_text(line: &str) -> String {
    let mut answer = ModelAnswer::withheld();
    answer.stale.clear();
    answer.evidence = vec![line.into()];
    serde_json::to_string(&answer).unwrap()
}

/// What a session output was recorded to have been made from.
#[derive(Clone, Default)]
struct Inputs {
    content: Vec<ContentRef>,
    events: Vec<Uuid>,
}

struct World {
    store: Arc<MemoryCommitPort>,
    recorder: Arc<MemoryRecoveryRecord>,
    ids: FakeId,
    clock: FakeClock,
    topic: Uuid,
    /// Explicit ledger identities of fixture events, so two worlds that differ
    /// only in what an output was made from have the same ids and positions.
    fixture: AtomicU64,
}

impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let recorder = Arc::new(MemoryRecoveryRecord::default());
        recorder.init(id(0x5001)).await.unwrap();
        let ids = FakeId::new(1, 1);
        let clock = FakeClock::new(1_000);
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &person(OWNER),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Topic".into(),
                purpose: "Purpose".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        let world = Self {
            store,
            recorder,
            ids,
            clock,
            topic,
            fixture: AtomicU64::new(0),
        };
        for member in [MEMBER, ADMIN] {
            handle_membership(
                world.store.as_ref(),
                world.store.clone(),
                &world.ids,
                &world.clock,
                &person(OWNER),
                MembershipRequest {
                    command_id: world.ids.next_uuid(),
                    topic_id: world.topic,
                    member_id: id(member),
                    action: MembershipAction::Admit,
                },
            )
            .await
            .unwrap();
        }
        world
    }

    async fn designate_admin(&self, account: u128) {
        designate_sharing_admin(
            SharingPolicyCommandPorts {
                commit: self.store.as_ref(),
                ledger: self.store.as_ref(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &person(OWNER),
            id(account),
            true,
            self.ids.next_uuid(),
        )
        .await
        .unwrap();
    }

    async fn send(
        &self,
        who: u128,
        command: u128,
        action: WorkbenchActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        let recording = RecordingCommitPort::new(self.store.clone(), self.recorder.clone());
        handle_workbench(
            WorkbenchCommandPorts {
                commit: &recording,
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &StubExtractionPort::new(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &person(who),
            WorkbenchCommandWire {
                command_id: id(command),
                topic_id: self.topic,
                action,
            },
        )
        .await
    }

    async fn command(&self, who: u128, action: WorkbenchActionWire) -> Uuid {
        self.send(who, self.ids.next_uuid().as_u128(), action)
            .await
            .unwrap()
            .target_id
    }

    async fn register(&self, who: u128, audience: &str, text: &str) -> Uuid {
        self.command(
            who,
            WorkbenchActionWire::RegisterMaterial {
                filename: "memo.md".into(),
                title: format!("{text} title"),
                body: text.into(),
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

    async fn revise(&self, who: u128, material: Uuid, version: u64, text: &str) {
        self.command(
            who,
            WorkbenchActionWire::ReviseMaterial {
                material_id: material,
                version,
                filename: "memo.md".into(),
                body: text.into(),
                reason: "Edit".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await;
    }

    /// The stored references and events of a material's stream.
    fn stream(&self, material: Uuid) -> Vec<RecordedDomainEvent> {
        self.store
            .events()
            .into_iter()
            .filter(|recorded| recorded.header.stream_id == material)
            .collect()
    }

    fn body(&self, material: Uuid, version: u64) -> ContentRef {
        self.stream(material)
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::MaterialRegistered(event) if version == 1 => Some(event.body),
                DomainEvent::MaterialRevised(event) if event.version == version => Some(event.body),
                _ => None,
            })
            .unwrap()
    }

    fn title(&self, material: Uuid) -> ContentRef {
        self.stream(material)
            .into_iter()
            .find_map(|recorded| match recorded.event {
                DomainEvent::MaterialRegistered(event) => Some(event.title),
                _ => None,
            })
            .unwrap()
    }

    fn registration_event(&self, material: Uuid) -> Uuid {
        self.stream(material)[0].header.event_id
    }

    fn request_event(&self, material: Uuid) -> Uuid {
        self.stream(material)
            .into_iter()
            .find(|recorded| matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_)))
            .unwrap()
            .header
            .event_id
    }

    async fn append(
        &self,
        stream: Uuid,
        version: u64,
        actor: u128,
        event: DomainEvent,
        writes: Vec<ContentWrite>,
    ) -> Uuid {
        let n = u128::from(self.fixture.fetch_add(1, Ordering::SeqCst));
        let event_id = id(0xE000_0000 + n);
        self.store
            .commit(CommitBatch {
                topic_guard: None,
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version,
                }],
                events: vec![RecordedDomainEvent {
                    header: ideapot_kernel::hashchain::EventHeader {
                        schema_version: 1,
                        event_id,
                        causation_id: id(0xdead),
                        correlation_id: id(0xdead),
                        actor: person(actor).actor,
                        recorded_at: 1,
                        stream_id: stream,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: writes,
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(actor),
                        command_type: "Fixture".into(),
                        scope_marker: stream.to_string(),
                        key: id(0xF000_0000 + n),
                    },
                    request_digest: [0; 32],
                    result_bytes: vec![],
                },
            })
            .await
            .unwrap();
        event_id
    }

    async fn claim_citing(&self, who: u128, material: Uuid, version: u64) -> Uuid {
        let claim = self
            .command(
                who,
                WorkbenchActionWire::RecordClaim {
                    body: "Claim".into(),
                    form: "Insight".into(),
                    state: "Verified fact".into(),
                    evidence: vec![MaterialCitationWire {
                        material_id: material,
                        version,
                    }],
                    condition: None,
                    scope: Some("This topic".into()),
                    review_result: Some("Reviewed source".into()),
                    interprets: Vec::new(),
                },
            )
            .await;
        self.store
            .events()
            .into_iter()
            .find(|recorded| matches!(&recorded.event, DomainEvent::ClaimRecorded(event) if event.claim_id == claim))
            .unwrap()
            .header
            .event_id
    }

    fn session(&self, owner: u128, number: u128) -> Session<'_> {
        Session {
            world: self,
            owner,
            id: id(0x5000 + number),
            version: 0,
            opened: false,
        }
    }

    async fn snapshot(&self) -> WorkbenchSnapshot {
        self.store
            .workbench_snapshot(self.topic)
            .await
            .unwrap()
            .unwrap()
    }

    async fn view(&self, session: Uuid) -> AiSessionView {
        self.store.session_content(session).await.unwrap().unwrap()
    }

    /// The impact of `session` as `viewer` would evaluate it now.
    async fn impact(&self, viewer: u128, session: Uuid) -> AiImpact {
        AiImpact::evaluate(
            id(viewer),
            &self.snapshot().await,
            &self.view(session).await,
        )
    }

    fn sharing(&self) -> SharingService {
        SharingService::new(self.store.clone(), self.store.clone(), self.store.clone())
    }

    async fn share(&self, session: Uuid, turns: &[ContentRef], summaries: &[Uuid]) -> Vec<Uuid> {
        let items: Vec<ShareSelectionWire> = turns
            .iter()
            .map(|turn| ShareSelectionWire::Turn {
                session_id: session,
                turn_id: turn.content_id,
            })
            .chain(summaries.iter().map(|summary| ShareSelectionWire::Summary {
                session_id: session,
                summary_id: *summary,
            }))
            .collect();
        let preview = self
            .sharing()
            .preview(
                id(OWNER),
                SharingPreviewRequestWire {
                    topic_id: self.topic,
                    items: items.clone(),
                    recipients: vec![id(MEMBER)],
                },
            )
            .await
            .unwrap();
        handle_share_items(
            ShareItemsPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                sessions: self.store.clone(),
                content: self.store.clone(),
                ids: &self.ids,
                clock: &self.clock,
            },
            &person(OWNER),
            ideapot_wire::sharing::ShareItemsWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                items,
                recipients: vec![id(MEMBER)],
                expected_versions: preview.expected_versions,
            },
        )
        .await
        .unwrap()
    }

    async fn approve(&self) {
        approve_data_processing(
            self.store.as_ref(),
            &self.ids,
            &self.clock,
            &person(OWNER),
            ApproveDataProcessing {
                provider: MODEL_PROVIDER.into(),
                model_id: "gpt-6-luna".into(),
                purpose: MODEL_PURPOSE.into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: id(OWNER),
                criteria: Default::default(),
                approved_topic_ids: vec![self.topic],
            },
            self.ids.next_uuid(),
        )
        .await
        .unwrap();
    }
}

/// One member's private AI session, written as ledger facts with explicit
/// identities.
struct Session<'w> {
    world: &'w World,
    owner: u128,
    id: Uuid,
    version: u64,
    opened: bool,
}

/// A turn or summary made in a session: the references of its question and
/// answer (a summary has its output for both).
struct Made {
    question: ContentRef,
    answer: ContentRef,
}

impl Session<'_> {
    async fn push(&mut self, event: AiSessionEvent, writes: Vec<ContentWrite>) -> Uuid {
        if !self.opened {
            self.opened = true;
            self.version = 1;
            self.world
                .append(
                    self.id,
                    0,
                    self.owner,
                    DomainEvent::AiSession(AiSessionEvent::SessionOpened {
                        session_id: self.id,
                        topic_id: self.world.topic,
                        owner_id: id(self.owner),
                        title: reference(0x8001),
                        purpose: reference(0x8002),
                        question_limit: 10,
                    }),
                    vec![
                        ContentWrite {
                            reference: reference(0x8001),
                            body: "Topic".into(),
                        },
                        ContentWrite {
                            reference: reference(0x8002),
                            body: "Purpose".into(),
                        },
                    ],
                )
                .await;
            // The title and purpose references are shared by every session.
        }
        let event_id = self
            .world
            .append(
                self.id,
                self.version,
                self.owner,
                DomainEvent::AiSession(event),
                writes,
            )
            .await;
        self.version += 1;
        event_id
    }

    async fn evidence(&mut self, output: &ContentRef, purpose: &str, inputs: Inputs) {
        self.push(
            AiSessionEvent::EvidenceUsed {
                output_id: output.clone(),
                purpose: purpose.into(),
                facilitation_mode: None,
                recipient_id: id(self.owner),
                model_id: "test-model".into(),
                assembly_version: "recorded-lineage".into(),
                used_content: inputs.content,
                used_event_ids: inputs.events,
                authorization_position: 1,
                excluded_count: 0,
                excluded_reason: String::new(),
            },
            vec![],
        )
        .await;
    }

    /// A question and its answer; `inputs` is what the answer's recorded
    /// provenance names, or `None` for an output from before provenance.
    async fn turn(&mut self, number: u128, text: &str, inputs: Option<Inputs>) -> Made {
        let question = reference(0x9000 + number * 10);
        let answer = reference(0x9000 + number * 10 + 1);
        self.push(
            AiSessionEvent::QuestionAnswered {
                session_id: self.id,
                owner_id: id(self.owner),
                question: question.clone(),
                answer: answer.clone(),
            },
            vec![
                ContentWrite {
                    reference: question.clone(),
                    body: format!("Question {number}"),
                },
                ContentWrite {
                    reference: answer.clone(),
                    body: answer_text(text),
                },
            ],
        )
        .await;
        if let Some(inputs) = inputs {
            self.evidence(&answer, "private-question", inputs).await;
        }
        Made { question, answer }
    }

    /// An output of one purpose (a check, a draft, a wording suggestion): its
    /// stored request and its stored output body, recorded as made from `inputs`.
    async fn purposed(
        &mut self,
        number: u128,
        purpose: &str,
        request: &str,
        output: &str,
        inputs: Inputs,
    ) -> Made {
        let question = reference(0x9000 + number * 10);
        let answer = reference(0x9000 + number * 10 + 1);
        self.push(
            AiSessionEvent::QuestionAnswered {
                session_id: self.id,
                owner_id: id(self.owner),
                question: question.clone(),
                answer: answer.clone(),
            },
            vec![
                ContentWrite {
                    reference: question.clone(),
                    body: request.into(),
                },
                ContentWrite {
                    reference: answer.clone(),
                    body: output.into(),
                },
            ],
        )
        .await;
        self.evidence(&answer, purpose, inputs).await;
        Made { question, answer }
    }

    async fn summary(
        &mut self,
        number: u128,
        text: &str,
        turns: Vec<ContentRef>,
        materials: Vec<(Uuid, u64)>,
        inputs: Option<Inputs>,
    ) -> Made {
        let output = reference(0x9000 + number * 10 + 2);
        self.push(
            AiSessionEvent::SummaryComposed {
                session_id: self.id,
                owner_id: id(self.owner),
                summary_id: output.content_id,
                turns,
                materials: materials
                    .into_iter()
                    .map(|(material_id, version)| MaterialCitation {
                        material_id,
                        version,
                    })
                    .collect(),
                output: output.clone(),
            },
            vec![ContentWrite {
                reference: output.clone(),
                body: answer_text(text),
            }],
        )
        .await;
        if let Some(inputs) = inputs {
            self.evidence(&output, "share-summary", inputs).await;
        }
        Made {
            question: output.clone(),
            answer: output,
        }
    }
}

fn used(content: Vec<ContentRef>) -> Option<Inputs> {
    Some(Inputs {
        content,
        events: Vec::new(),
    })
}

fn by_events(events: Vec<Uuid>) -> Option<Inputs> {
    Some(Inputs {
        content: Vec::new(),
        events,
    })
}

/// M (two versions), the claim citing it, an unrelated material U and the
/// owner's session with copies of both, as the plan's matrix lays them out.
struct Case {
    w: World,
    m: Uuid,
    u: Uuid,
    session: Uuid,
    /// Copies of M: the content path, the event path, the title path.
    a: Made,
    a_event: Made,
    a_title: Made,
    /// A summary naming M, and one that only selected the copy `a`.
    s_materials: Made,
    s_selected: Made,
    /// A legacy summary (no provenance) naming M, and one selecting `a`.
    legacy_named: Made,
    legacy_selected: Made,
    /// A legacy turn that names nothing, and the claim-only turn.
    legacy_plain: Made,
    claim_only: Made,
    /// The unrelated turn and summary.
    u_turn: Made,
    u_summary: Made,
}

impl Case {
    async fn new() -> Self {
        let w = World::new().await;
        let m = w.register(OWNER, "Topic members", "Original M text").await;
        w.revise(OWNER, m, 1, "Original M text, second version")
            .await;
        let u = w.register(OWNER, "Topic members", "Unrelated U text").await;
        let claim_event = w.claim_citing(MEMBER, m, 2).await;
        let m_body = w.body(m, 2);
        let m_title = w.title(m);
        let m_registered = w.registration_event(m);
        let u_body = w.body(u, 1);
        let mut s = w.session(OWNER, 1);
        let session = s.id;
        let a = s.turn(1, "Copy of M by content", used(vec![m_body])).await;
        let a_event = s
            .turn(2, "Copy of M by event", by_events(vec![m_registered]))
            .await;
        let a_title = s.turn(3, "Copy of M by title", used(vec![m_title])).await;
        let s_materials = s
            .summary(4, "Summary naming M", vec![], vec![(m, 2)], used(vec![]))
            .await;
        let s_selected = s
            .summary(
                5,
                "Summary selecting a copy",
                vec![a.answer.clone()],
                vec![],
                used(vec![a.question.clone(), a.answer.clone()]),
            )
            .await;
        let legacy_named = s
            .summary(6, "Legacy summary naming M", vec![], vec![(m, 2)], None)
            .await;
        let legacy_selected = s
            .summary(
                7,
                "Legacy summary selecting a copy",
                vec![a.answer.clone()],
                vec![],
                None,
            )
            .await;
        let legacy_plain = s.turn(8, "Legacy answer", None).await;
        let claim_only = s
            .turn(
                9,
                "Answer that only cites a claim",
                by_events(vec![claim_event]),
            )
            .await;
        let u_turn = s
            .turn(10, "Unrelated answer", used(vec![u_body.clone()]))
            .await;
        let u_summary = s
            .summary(
                11,
                "Unrelated summary",
                vec![],
                vec![(u, 1)],
                used(vec![u_body]),
            )
            .await;
        Self {
            w,
            m,
            u,
            session,
            a,
            a_event,
            a_title,
            s_materials,
            s_selected,
            legacy_named,
            legacy_selected,
            legacy_plain,
            claim_only,
            u_turn,
            u_summary,
        }
    }

    fn copies(&self) -> BTreeSet<Uuid> {
        [
            &self.a,
            &self.a_event,
            &self.a_title,
            &self.s_materials,
            &self.s_selected,
            &self.legacy_named,
            &self.legacy_selected,
        ]
        .iter()
        .map(|made| made.answer.content_id)
        .collect()
    }

    fn others(&self) -> BTreeSet<Uuid> {
        [
            &self.legacy_plain,
            &self.claim_only,
            &self.u_turn,
            &self.u_summary,
        ]
        .iter()
        .map(|made| made.answer.content_id)
        .collect()
    }

    async fn request(&self, who: u128, command: u128) {
        self.w
            .send(who, command, delete(self.m))
            .await
            .expect("the request is accepted");
    }
}

/// A stored answer with one finding, as every purpose wraps it.
fn model_answer_with(line: &str) -> ModelAnswer {
    let mut answer = ModelAnswer::withheld();
    answer.stale.clear();
    answer.evidence = vec![line.into()];
    answer
}

#[tokio::test]
async fn erased_outputs_of_every_purpose_still_read_as_withheld() {
    use ideapot_application::ports::ai_session::{
        AreaImportance, BreadthDepthCheckOutput, BreadthDepthCheckRequest, CheckArea, RecordsUsed,
        WordingClarificationOutput, WordingClarificationProposal,
    };
    use ideapot_domain::ai_session::{
        BREADTH_DEPTH_CHECK_PURPOSE, CLAIM_DRAFT_PROPOSAL_PURPOSE, WORDING_CLARIFICATION_PURPOSE,
    };

    let w = World::new().await;
    let m = w.register(OWNER, "Topic members", "Original M text").await;
    let m_body = w.body(m, 1);
    let mut s = w.session(OWNER, 1);
    let session = s.id;
    let inputs = || Inputs {
        content: vec![m_body.clone()],
        events: Vec::new(),
    };
    let check = s
        .purposed(
            1,
            BREADTH_DEPTH_CHECK_PURPOSE,
            &serde_json::to_string(&BreadthDepthCheckRequest {
                areas: vec![CheckArea {
                    label: "Cost".into(),
                    importance: AreaImportance::Normal,
                }],
            })
            .unwrap(),
            &serde_json::to_string(&BreadthDepthCheckOutput {
                answer: model_answer_with("Finding from M"),
                considered_members: vec![id(OWNER)],
                unrepresented_members: Vec::new(),
                records_used: RecordsUsed::default(),
            })
            .unwrap(),
            inputs(),
        )
        .await;
    let pin = MaterialCitation {
        material_id: m,
        version: 1,
    };
    let draft = s
        .purposed(
            2,
            CLAIM_DRAFT_PROPOSAL_PURPOSE,
            &serde_json::to_string(
                &ideapot_application::services::claim_drafts::ClaimDraftRequest {
                    materials: vec![pin.clone()],
                },
            )
            .unwrap(),
            &serde_json::to_string(
                &ideapot_application::services::claim_drafts::ClaimDraftOutput {
                    body: "Draft text from M".into(),
                    citations: Vec::new(),
                    inputs: vec![pin],
                    partial_perspective: Default::default(),
                },
            )
            .unwrap(),
            inputs(),
        )
        .await;
    let mut wording = model_answer_with("Suggestion from M");
    wording.clarification = Some(WordingClarificationProposal {
        wording: "Clearer wording from M".into(),
        conditions: String::new(),
        uncertainty: String::new(),
        change_points: Vec::new(),
    });
    let suggestion = s
        .purposed(
            3,
            WORDING_CLARIFICATION_PURPOSE,
            "wording request",
            &serde_json::to_string(&WordingClarificationOutput {
                answer: wording,
                topic_version: 1,
                wording_version: 1,
                unchanged: false,
                premises_used: 0,
                premises_omitted: 0,
            })
            .unwrap(),
            inputs(),
        )
        .await;
    // A plain turn and a summary made from M, the outputs every other
    // purpose is read next to.
    let plain = s
        .turn(4, "Plain answer made from M", used(vec![m_body.clone()]))
        .await;
    let summary = s
        .summary(5, "Plain summary of M", vec![], vec![(m, 1)], used(vec![]))
        .await;
    let before = w.view(session).await;
    assert_eq!(before.breadth_depth_checks.len(), 1);
    assert_eq!(before.claim_drafts.len(), 1);
    assert_eq!(before.wording_clarifications.len(), 1);
    w.send(OWNER, 0x7001, delete(m)).await.unwrap();

    let present = |view: &AiSessionView, snapshot: &WorkbenchSnapshot, impact: &AiImpact| {
        (
            present_breadth_depth_checks(id(OWNER), snapshot, view, impact).unwrap(),
            present_claim_drafts(id(OWNER), snapshot, view, impact).unwrap(),
            present_wording_clarifications(id(OWNER), snapshot, view, impact).unwrap(),
        )
    };
    let snapshot = w.snapshot().await;
    let impact = w.impact(OWNER, session).await;
    let withheld_before = present(&before, &snapshot, &impact);
    for made in [&check, &draft, &suggestion] {
        assert!(impact.withholds(made.answer.content_id));
    }

    // Erased: every presenter still reads the session, and shows what a
    // withheld output showed, less the numbers that were stored in its body.
    let trace = RemovalTargets::trace(&snapshot, w.store.as_ref(), w.request_event(m))
        .await
        .unwrap()
        .unwrap();
    let report = erase_requested(w.store.as_ref(), &trace).await;
    assert!(report.texts_removed(), "{report:?}");
    for made in [&check, &draft, &suggestion] {
        assert_eq!(w.store.content(&made.answer), None, "an erased output");
        assert!(w.store.content(&made.question).is_some());
    }
    let after = w.view(session).await;
    // The plain turn and the summary are erased the same way and the session
    // still reads: the member's own question is not an output and stays, the
    // answer reads as withheld, and the summary's text is gone and withheld.
    assert_eq!(w.store.content(&plain.answer), None, "an erased answer");
    assert_eq!(w.store.content(&summary.answer), None, "an erased summary");
    assert!(w.store.content(&plain.question).is_some());
    for output in [&plain, &summary] {
        assert!(impact.withholds(output.answer.content_id));
    }
    let turn = after
        .turns
        .iter()
        .find(|turn| turn.answer_ref == plain.answer)
        .expect("the plain turn still reads");
    assert_eq!(turn.question, "Question 4");
    let mut plain_answer: ModelAnswer = serde_json::from_str(&turn.answer).unwrap();
    impact.present(plain.answer.content_id, &mut plain_answer);
    assert_eq!(plain_answer, ModelAnswer::withheld());
    assert!(after
        .summaries
        .iter()
        .any(|stored| stored.output == summary.answer));
    let (checks, drafts, suggestions) = present(&after, &snapshot, &impact);
    assert_eq!(checks.len(), 1);
    assert_eq!(checks[0].answer, ModelAnswer::withheld());
    assert!(checks[0].answer.coverage.is_empty() && checks[0].proposals.is_none());
    assert_eq!(checks[0].areas.len(), withheld_before.0[0].areas.len());
    assert_eq!(
        drafts, withheld_before.1,
        "a revoked draft shows its handle only"
    );
    assert_eq!(suggestions.len(), 1);
    assert!(suggestions[0].wording.is_empty());
    assert_eq!(suggestions[0].stale, withheld_before.2[0].stale);
    // Adopting the draft is refused the same way erased or not.
    let proposal = after.claim_drafts[0]
        .provenance
        .as_ref()
        .unwrap()
        .command_id;
    let recording = RecordingCommitPort::new(w.store.clone(), w.recorder.clone());
    let adopted = ideapot_application::services::workbench::handle_workbench_with_adoption(
        WorkbenchCommandPorts {
            commit: &recording,
            reads: w.store.clone(),
            access: w.store.clone(),
            blobs: &MemoryBlobStore::new(),
            content_store: w.store.as_ref(),
            extraction: &StubExtractionPort::new(),
            ids: &w.ids,
            clock: &w.clock,
        },
        Some(w.store.as_ref()),
        &person(OWNER),
        WorkbenchCommandWire {
            command_id: id(0x7002),
            topic_id: w.topic,
            action: WorkbenchActionWire::AdoptClaimDraft {
                session_id: session,
                proposal_id: proposal,
                claim: ClaimDraftReviewWire {
                    body: "Human claim".into(),
                    form: "Insight".into(),
                    state: "Uncertainty".into(),
                    evidence: vec![MaterialCitationWire {
                        material_id: m,
                        version: 1,
                    }],
                    condition: None,
                    scope: Some("This topic".into()),
                    review_result: None,
                    interprets: Vec::new(),
                },
            },
        },
    )
    .await;
    assert_eq!(adopted, Err(WorkbenchError::NotFound));
}

#[tokio::test]
async fn nothing_is_withheld_before_a_request() {
    let case = Case::new().await;
    let impact = case.w.impact(OWNER, case.session).await;
    for output in case.copies().iter().chain(&case.others()) {
        assert!(!impact.withholds(*output));
        assert!(!impact
            .stale(*output)
            .contains(&AiStaleReasonWire::SourceDeletionRequested));
    }
}

#[tokio::test]
async fn every_recorded_path_and_the_outputs_made_from_copies_are_withheld() {
    let case = Case::new().await;
    case.request(OWNER, 0x7001).await;
    for viewer in [OWNER, MEMBER, ADMIN] {
        let impact = case.w.impact(viewer, case.session).await;
        for output in case.copies() {
            assert!(impact.withholds(output), "{viewer}: {output}");
            assert_eq!(
                impact.stale(output),
                vec![AiStaleReasonWire::SourceDeletionRequested],
                "one reason, whoever reads"
            );
        }
        for output in case.others() {
            assert!(!impact.withholds(output), "{viewer}: {output}");
            assert!(!impact
                .stale(output)
                .contains(&AiStaleReasonWire::SourceDeletionRequested));
        }
    }
}

#[tokio::test]
async fn the_deletion_reason_is_told_only_to_the_registrant_and_a_persisted_administrator() {
    let case = Case::new().await;
    case.request(OWNER, 0x7010).await;
    let told = vec![AiStaleReasonWire::SourceDeletionRequested];
    let neutral = vec![AiStaleReasonWire::SourceWithdrawn];
    let snapshot = case.w.snapshot().await;
    let view = case.w.view(case.session).await;
    for (viewer, expected) in [(OWNER, &told), (MEMBER, &neutral), (ADMIN, &neutral)] {
        let impact =
            AiImpact::evaluate_for_reader(id(viewer), &snapshot, &view, case.w.store.as_ref())
                .await
                .unwrap();
        for output in case.copies() {
            assert!(
                impact.withholds(output),
                "{viewer}: withholding is unchanged"
            );
            assert_eq!(
                impact.stale(output),
                told,
                "{viewer}: the judgment is whole"
            );
            assert_eq!(impact.shown_stale(output), *expected, "{viewer}");
            let turn = view
                .turns
                .iter()
                .find(|turn| turn.answer_ref.content_id == output);
            if let Some(turn) = turn {
                let mut answer: ModelAnswer = serde_json::from_str(&turn.answer).unwrap();
                impact.present(output, &mut answer);
                let mut shown = ModelAnswer::withheld();
                shown.stale = expected.clone();
                assert_eq!(answer, shown, "{viewer}: no text, only the reader's reason");
            }
        }
        for output in case.others() {
            assert_eq!(
                impact.shown_stale(output),
                impact.stale(output),
                "{viewer}: an output that is not withheld shows its reasons as they are"
            );
        }
    }
    // A persisted administrator who can see the original is told; the list is
    // read from the store when the output is presented.
    case.w.designate_admin(ADMIN).await;
    let snapshot = case.w.snapshot().await;
    let impact = AiImpact::evaluate_for_reader(id(ADMIN), &snapshot, &view, case.w.store.as_ref())
        .await
        .unwrap();
    assert!(case
        .copies()
        .iter()
        .all(|output| impact.shown_stale(*output) == told));
    // An ordinary member stays neutral after the designation.
    let impact = AiImpact::evaluate_for_reader(id(MEMBER), &snapshot, &view, case.w.store.as_ref())
        .await
        .unwrap();
    assert!(case
        .copies()
        .iter()
        .all(|output| impact.shown_stale(*output) == neutral));
}

#[tokio::test]
async fn the_presenters_tell_the_deletion_only_to_a_session_owner_who_may_ask_about_it() {
    use ideapot_application::ports::ai_session::{
        AreaImportance, BreadthDepthCheckOutput, BreadthDepthCheckRequest, CheckArea, RecordsUsed,
        WordingClarificationOutput, WordingClarificationProposal,
    };
    use ideapot_domain::ai_session::{BREADTH_DEPTH_CHECK_PURPOSE, WORDING_CLARIFICATION_PURPOSE};

    /// A check and a wording suggestion made from `body`, numbered `number`
    /// and the next one.
    async fn check_and_suggestion(
        s: &mut Session<'_>,
        number: u128,
        body: &ContentRef,
    ) -> (Made, Made) {
        let inputs = || Inputs {
            content: vec![body.clone()],
            events: Vec::new(),
        };
        let check = s
            .purposed(
                number,
                BREADTH_DEPTH_CHECK_PURPOSE,
                &serde_json::to_string(&BreadthDepthCheckRequest {
                    areas: vec![CheckArea {
                        label: "Cost".into(),
                        importance: AreaImportance::Normal,
                    }],
                })
                .unwrap(),
                &serde_json::to_string(&BreadthDepthCheckOutput {
                    answer: model_answer_with("Finding from M"),
                    considered_members: vec![id(OWNER)],
                    unrepresented_members: Vec::new(),
                    records_used: RecordsUsed::default(),
                })
                .unwrap(),
                inputs(),
            )
            .await;
        let mut wording = model_answer_with("Suggestion from M");
        wording.clarification = Some(WordingClarificationProposal {
            wording: "Clearer wording from M".into(),
            conditions: String::new(),
            uncertainty: String::new(),
            change_points: Vec::new(),
        });
        let suggestion = s
            .purposed(
                number + 1,
                WORDING_CLARIFICATION_PURPOSE,
                "wording request",
                &serde_json::to_string(&WordingClarificationOutput {
                    answer: wording,
                    topic_version: 1,
                    wording_version: 1,
                    unchanged: false,
                    premises_used: 0,
                    premises_omitted: 0,
                })
                .unwrap(),
                inputs(),
            )
            .await;
        (check, suggestion)
    }

    let told = vec![AiStaleReasonWire::SourceDeletionRequested];
    let neutral = vec![AiStaleReasonWire::SourceWithdrawn];
    // MEMBER neither registered M nor is an administrator; OWNER registered it.
    // Each owns the session whose outputs are presented to them (every session
    // of a world shares one title and purpose reference, so each gets a world).
    for (owner, expected) in [(MEMBER, &neutral), (OWNER, &told)] {
        let w = World::new().await;
        let m = w.register(OWNER, "Topic members", "Original M text").await;
        let m_body = w.body(m, 1);
        let mut s = w.session(owner, 1);
        let (check, suggestion) = check_and_suggestion(&mut s, 1, &m_body).await;
        let session = s.id;
        w.send(OWNER, 0x7001, delete(m)).await.unwrap();
        let snapshot = w.snapshot().await;
        let view = w.view(session).await;
        let impact = AiImpact::evaluate_for_reader(id(owner), &snapshot, &view, w.store.as_ref())
            .await
            .unwrap();
        for output in [&check, &suggestion] {
            assert!(impact.withholds(output.answer.content_id), "{owner}");
        }
        let checks = present_breadth_depth_checks(id(owner), &snapshot, &view, &impact).unwrap();
        assert_eq!(checks.len(), 1);
        assert_eq!(checks[0].check_id, check.answer.content_id);
        assert_eq!(checks[0].answer.stale, *expected, "{owner}");
        let mut shown = ModelAnswer::withheld();
        shown.stale = expected.clone();
        assert_eq!(
            checks[0].answer, shown,
            "{owner}: no text, the reader's reason"
        );
        let suggestions =
            present_wording_clarifications(id(owner), &snapshot, &view, &impact).unwrap();
        assert_eq!(suggestions.len(), 1);
        assert!(suggestions[0].wording.is_empty(), "{owner}");
        assert_eq!(suggestions[0].stale, *expected, "{owner}");
    }
}

#[tokio::test]
async fn a_persisted_administrator_who_cannot_see_the_original_is_not_told() {
    let w = World::new().await;
    let m = w.register(OWNER, "Only me", "Private original text").await;
    let mut s = w.session(OWNER, 1);
    let copy = s
        .turn(1, "Copy of the private original", used(vec![w.body(m, 1)]))
        .await;
    let session = s.id;
    w.designate_admin(ADMIN).await;
    w.send(OWNER, 0x7001, delete(m)).await.unwrap();
    let snapshot = w.snapshot().await;
    let view = w.view(session).await;
    for (viewer, expected) in [
        (OWNER, vec![AiStaleReasonWire::SourceDeletionRequested]),
        (ADMIN, vec![AiStaleReasonWire::SourceWithdrawn]),
    ] {
        let impact = AiImpact::evaluate_for_reader(id(viewer), &snapshot, &view, w.store.as_ref())
            .await
            .unwrap();
        assert!(
            impact.withholds(copy.answer.content_id),
            "{viewer}: withholding is unchanged"
        );
        assert_eq!(
            impact.stale(copy.answer.content_id),
            vec![AiStaleReasonWire::SourceDeletionRequested],
            "{viewer}: the judgment is whole"
        );
        assert_eq!(
            impact.shown_stale(copy.answer.content_id),
            expected,
            "{viewer}"
        );
    }
}

#[tokio::test]
async fn a_withheld_answer_has_no_text_and_an_unrelated_one_is_untouched() {
    let case = Case::new().await;
    case.request(OWNER, 0x7002).await;
    let impact = case.w.impact(OWNER, case.session).await;
    let view = case.w.view(case.session).await;
    for turn in &view.turns {
        let mut answer: ModelAnswer = serde_json::from_str(&turn.answer).unwrap();
        let before = serde_json::to_string(&answer).unwrap();
        impact.present(turn.answer_ref.content_id, &mut answer);
        if case.copies().contains(&turn.answer_ref.content_id) {
            assert_eq!(answer, ModelAnswer::withheld());
        } else {
            answer.stale.clear();
            assert_eq!(serde_json::to_string(&answer).unwrap(), before);
        }
    }
}

#[tokio::test]
async fn the_removal_targets_are_the_versions_and_the_copies_and_say_what_is_unknown() {
    let case = Case::new().await;
    case.request(OWNER, 0x7003).await;
    let cause = case.w.request_event(case.m);
    let snapshot = case.w.snapshot().await;
    let targets = RemovalTargets::trace(&snapshot, case.w.store.as_ref(), cause)
        .await
        .unwrap()
        .expect("the request is in the ledger");
    assert_eq!(targets.cause_event_id(), cause);
    assert_eq!(targets.material_id(), case.m);
    assert_eq!(targets.requested_version(), 2);
    let originals: Vec<_> = targets
        .targets()
        .iter()
        .filter(|target| target.kind != RemovalKind::AiOutput)
        .collect();
    assert_eq!(
        originals
            .iter()
            .map(|target| (target.kind, target.material_version))
            .collect::<Vec<_>>(),
        vec![
            (RemovalKind::OriginalText, 1),
            (RemovalKind::OriginalText, 2)
        ]
    );
    assert_eq!(
        originals[0].content,
        vec![case.w.title(case.m), case.w.body(case.m, 1)]
    );
    assert_eq!(originals[1].content, vec![case.w.body(case.m, 2)]);
    let outputs: BTreeSet<Uuid> = targets
        .targets()
        .iter()
        .filter(|target| target.kind == RemovalKind::AiOutput)
        .map(|target| target.content[0].content_id)
        .collect();
    // A legacy output that names nothing is not listed as a copy.
    assert!(!outputs.contains(&case.legacy_plain.answer.content_id));
    assert_eq!(outputs, case.copies());
    for target in targets.targets() {
        assert_eq!(target.cause_event_id, cause);
        assert_eq!(target.material_id, case.m);
    }
    assert_eq!(
        targets.trace_status(),
        TraceStatus::Incomplete { untraced: 1 },
        "the legacy answer that names nothing is unknown, not free of a copy"
    );
    assert_eq!(
        targets.untraced(),
        std::slice::from_ref(&case.legacy_plain.answer)
    );
    // The claim is a member's record and the unrelated outputs are not copies.
    for other in [&case.claim_only, &case.u_turn, &case.u_summary] {
        assert!(!outputs.contains(&other.answer.content_id));
    }
}

#[tokio::test]
async fn a_trace_with_every_dependency_recorded_is_complete_and_a_stranger_sees_only_the_original()
{
    let w = World::new().await;
    let m = w.register(OWNER, "Topic members", "Original M text").await;
    let mut session = w.session(OWNER, 1);
    session.turn(1, "Copy", used(vec![w.body(m, 1)])).await;
    w.send(OWNER, 0x7004, delete(m)).await.unwrap();
    let snapshot = w.snapshot().await;
    let targets = RemovalTargets::trace(&snapshot, w.store.as_ref(), w.request_event(m))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(targets.trace_status(), TraceStatus::Complete);
    assert!(targets.untraced().is_empty());
    assert_eq!(
        RemovalTargets::trace(&snapshot, w.store.as_ref(), id(0xbad))
            .await
            .unwrap(),
        None
    );
    let kinds = |viewer: u128| {
        targets
            .visible_to(id(viewer))
            .iter()
            .map(|target| target.kind)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        kinds(OWNER),
        vec![RemovalKind::OriginalText, RemovalKind::AiOutput]
    );
    assert_eq!(
        kinds(MEMBER),
        vec![RemovalKind::OriginalText],
        "another member's private output is not listed to them"
    );
    assert!(targets.visible_to(id(0xbeef)).is_empty());
}

#[tokio::test]
async fn an_output_shared_with_a_member_is_listed_to_them_too() {
    let w = World::new().await;
    let m = w.register(OWNER, "Topic members", "Original M text").await;
    let mut session = w.session(OWNER, 1);
    let copy = session.turn(1, "Copy", used(vec![w.body(m, 1)])).await;
    let session_id = session.id;
    w.share(session_id, std::slice::from_ref(&copy.answer), &[])
        .await;
    w.send(OWNER, 0x7005, delete(m)).await.unwrap();
    let snapshot = w.snapshot().await;
    let targets = RemovalTargets::trace(&snapshot, w.store.as_ref(), w.request_event(m))
        .await
        .unwrap()
        .unwrap();
    let kinds: Vec<_> = targets
        .visible_to(id(MEMBER))
        .iter()
        .map(|target| target.kind)
        .collect();
    assert_eq!(
        kinds,
        vec![RemovalKind::OriginalText, RemovalKind::AiOutput]
    );
    assert!(targets
        .visible_to(id(ADMIN))
        .iter()
        .all(|target| target.kind != RemovalKind::AiOutput));
}

#[tokio::test]
async fn a_share_made_before_the_request_reads_back_without_text_and_an_unrelated_one_is_unchanged()
{
    let case = Case::new().await;
    let shares = case
        .w
        .share(
            case.session,
            &[case.a.answer.clone(), case.u_turn.answer.clone()],
            &[
                case.s_selected.answer.content_id,
                case.u_summary.answer.content_id,
            ],
        )
        .await;
    let read = |who: u128| {
        let service = case.w.sharing();
        let topic = case.w.topic;
        async move {
            let received = service.received(id(MEMBER), topic).await.unwrap();
            let own = service.own_shares(id(OWNER), topic).await.unwrap();
            let _ = who;
            (received, own)
        }
    };
    let (received_before, own_before) = read(MEMBER).await;
    assert!(received_before.iter().all(|item| item
        .content
        .answer
        .as_ref()
        .unwrap()
        .evidence
        .len()
        == 1));
    case.request(OWNER, 0x7005).await;
    let (received, own) = read(MEMBER).await;
    let by_share = |items: &[ideapot_wire::sharing::SharedItemWire], share: Uuid| {
        serde_json::to_string(
            &items
                .iter()
                .find(|item| item.share_id == share)
                .unwrap()
                .content,
        )
        .unwrap()
    };
    let before_by_share = |share: Uuid| by_share(&received_before, share);
    for withheld in [shares[0], shares[2]] {
        let content = &received
            .iter()
            .find(|item| item.share_id == withheld)
            .unwrap()
            .content;
        let answer = content.answer.as_ref().unwrap();
        assert!(answer.evidence.is_empty() && answer.hypotheses.is_empty());
        assert!(answer.unknowns.is_empty() && answer.follow_up.is_none());
        // The recipient may not ask about the deletion: the reason is the one
        // of an output whose source is gone, never the deletion request.
        assert_eq!(content.stale, vec![AiStaleReasonWire::SourceWithdrawn]);
        assert_eq!(answer.stale, vec![AiStaleReasonWire::SourceWithdrawn]);
        assert!(content.inputs.is_empty());
        assert!(!serde_json::to_string(content)
            .unwrap()
            .contains("Copy of M"));
    }
    for unrelated in [shares[1], shares[3]] {
        assert_eq!(
            by_share(&received, unrelated),
            before_by_share(unrelated),
            "an unrelated share is byte for byte what it was"
        );
    }
    assert_eq!(
        own.len(),
        own_before.len(),
        "the owner's list keeps its rows"
    );
    for item in &own {
        let answer = item.content.answer.as_ref().unwrap();
        if shares[0] == item.share_id || shares[2] == item.share_id {
            assert!(answer.evidence.is_empty());
            assert_eq!(
                item.content.stale,
                vec![AiStaleReasonWire::SourceDeletionRequested]
            );
        } else {
            assert_eq!(answer.evidence.len(), 1);
        }
    }
}

#[tokio::test]
async fn an_erased_shared_summary_and_answer_still_read_without_text_for_each_reader() {
    use ideapot_wire::sharing::{OwnShareWire, SharedItemWire};

    let case = Case::new().await;
    let shares = case
        .w
        .share(
            case.session,
            &[case.a.answer.clone(), case.u_turn.answer.clone()],
            &[
                case.s_selected.answer.content_id,
                case.u_summary.answer.content_id,
            ],
        )
        .await;
    let (copy_turn, unrelated_turn, copy_summary, unrelated_summary) =
        (shares[0], shares[1], shares[2], shares[3]);
    let service = case.w.sharing();
    let topic = case.w.topic;
    let received_before = service.received(id(MEMBER), topic).await.unwrap();
    let own_before = service.own_shares(id(OWNER), topic).await.unwrap();
    let json = |content: &ideapot_wire::sharing::SharingContentWire| {
        serde_json::to_string(content).unwrap()
    };
    let received_json = |items: &[SharedItemWire], share: Uuid| {
        json(
            &items
                .iter()
                .find(|item| item.share_id == share)
                .unwrap()
                .content,
        )
    };
    let own_json = |items: &[OwnShareWire], share: Uuid| {
        json(
            &items
                .iter()
                .find(|item| item.share_id == share)
                .unwrap()
                .content,
        )
    };
    for (share, text) in [
        (copy_turn, "Copy of M by content"),
        (copy_summary, "Summary selecting a copy"),
    ] {
        assert!(received_json(&received_before, share).contains(text));
        assert!(own_json(&own_before, share).contains(text));
    }

    // The request, then the erasure of the stored text it lists.
    case.request(OWNER, 0x7020).await;
    let snapshot = case.w.snapshot().await;
    let targets = RemovalTargets::trace(
        &snapshot,
        case.w.store.as_ref(),
        case.w.request_event(case.m),
    )
    .await
    .unwrap()
    .unwrap();
    let report = erase_requested(case.w.store.as_ref(), &targets).await;
    assert!(report.texts_removed(), "{report:?}");
    for erased in [&case.a, &case.s_selected] {
        assert_eq!(case.w.store.content(&erased.answer), None);
    }
    for kept in [&case.u_turn, &case.u_summary] {
        assert!(case.w.store.content(&kept.answer).is_some());
    }

    // The session read keeps the summary by its output reference and the
    // answer of the turn reads as withheld; no text of either is left.
    let view = case.w.view(case.session).await;
    let summary = view
        .summaries
        .iter()
        .find(|stored| stored.output == case.s_selected.answer)
        .expect("the erased summary is still in the session");
    assert_eq!(summary.summary_id, case.s_selected.answer.content_id);
    let turn = view
        .turns
        .iter()
        .find(|turn| turn.answer_ref == case.a.answer)
        .expect("the erased turn is still in the session");
    assert_eq!(
        serde_json::from_str::<ModelAnswer>(&turn.answer).unwrap(),
        ModelAnswer::withheld()
    );
    assert!(!format!("{view:?}").contains("Copy of M by content"));
    assert!(!format!("{view:?}").contains("Summary selecting a copy"));

    // The shared reads still succeed, carry no text, and tell each reader
    // the reason that reader may be told.
    let received = service
        .received(id(MEMBER), topic)
        .await
        .expect("the recipient's read survives the erasure");
    let own = service
        .own_shares(id(OWNER), topic)
        .await
        .expect("the sharer's read survives the erasure");
    assert_eq!(received.len(), received_before.len());
    assert_eq!(own.len(), own_before.len());
    let withheld_reads = [
        (
            received
                .iter()
                .map(|item| (item.share_id, &item.content))
                .collect::<Vec<_>>(),
            AiStaleReasonWire::SourceWithdrawn,
        ),
        (
            own.iter()
                .map(|item| (item.share_id, &item.content))
                .collect::<Vec<_>>(),
            AiStaleReasonWire::SourceDeletionRequested,
        ),
    ];
    for (items, reason) in withheld_reads {
        for (share, kind) in [(copy_turn, "Q&A"), (copy_summary, "AI summary")] {
            let content = items
                .iter()
                .find(|(listed, _)| *listed == share)
                .map(|(_, content)| *content)
                .expect("the share is still listed");
            assert_eq!(content.kind, kind);
            assert_eq!(
                content.answer,
                Some(ideapot_wire::AiAnswerWire::withheld(vec![reason])),
                "{reason:?}: no text of the answer, the reader's reason only"
            );
            assert_eq!(content.stale, vec![reason]);
            assert!(content.body.is_empty() && content.inputs.is_empty());
            let text = json(content);
            assert!(!text.contains("Copy of M by content"), "{text}");
            assert!(!text.contains("Summary selecting a copy"), "{text}");
        }
    }
    // An unrelated share is byte for byte what it was, for both readers.
    for share in [unrelated_turn, unrelated_summary] {
        assert_eq!(
            received_json(&received, share),
            received_json(&received_before, share)
        );
        assert_eq!(own_json(&own, share), own_json(&own_before, share));
    }
}

#[tokio::test]
async fn a_copy_is_neither_previewed_nor_confirmed_for_sharing_and_a_stale_preview_loses() {
    let case = Case::new().await;
    // A preview taken before the request.
    let items = vec![ShareSelectionWire::Turn {
        session_id: case.session,
        turn_id: case.a.answer.content_id,
    }];
    let before = case
        .w
        .sharing()
        .preview(
            id(OWNER),
            SharingPreviewRequestWire {
                topic_id: case.w.topic,
                items: items.clone(),
                recipients: vec![id(MEMBER)],
            },
        )
        .await
        .expect("the copy can be previewed before the request");
    case.request(OWNER, 0x7006).await;
    let events = case.w.store.event_count();
    let confirmed = handle_share_items(
        ShareItemsPorts {
            commit: case.w.store.as_ref(),
            reads: case.w.store.clone(),
            sessions: case.w.store.clone(),
            content: case.w.store.clone(),
            ids: &case.w.ids,
            clock: &case.w.clock,
        },
        &person(OWNER),
        ideapot_wire::sharing::ShareItemsWire {
            command_id: case.w.ids.next_uuid(),
            topic_id: case.w.topic,
            items,
            recipients: vec![id(MEMBER)],
            expected_versions: before.expected_versions,
        },
    )
    .await;
    assert!(
        confirmed.is_err(),
        "the earlier preview cannot be confirmed"
    );
    assert_eq!(case.w.store.event_count(), events, "and shares nothing");
    for copy in [&case.a, &case.s_materials, &case.s_selected, &case.a_title] {
        let selection = if copy.question == copy.answer {
            ShareSelectionWire::Summary {
                session_id: case.session,
                summary_id: copy.answer.content_id,
            }
        } else {
            ShareSelectionWire::Turn {
                session_id: case.session,
                turn_id: copy.answer.content_id,
            }
        };
        let preview = case
            .w
            .sharing()
            .preview(
                id(OWNER),
                SharingPreviewRequestWire {
                    topic_id: case.w.topic,
                    items: vec![selection],
                    recipients: vec![id(MEMBER)],
                },
            )
            .await;
        assert!(
            matches!(preview, Err(SharingError::Invalid(_))),
            "{:?}",
            copy.answer
        );
    }
    case.w
        .sharing()
        .preview(
            id(OWNER),
            SharingPreviewRequestWire {
                topic_id: case.w.topic,
                items: vec![ShareSelectionWire::Turn {
                    session_id: case.session,
                    turn_id: case.u_turn.answer.content_id,
                }],
                recipients: vec![id(MEMBER)],
            },
        )
        .await
        .expect("an unrelated answer is still shareable");
}

#[tokio::test]
async fn sending_the_same_request_again_changes_nothing_and_a_revision_is_refused() {
    let case = Case::new().await;
    case.w.designate_admin(ADMIN).await;
    case.request(OWNER, 0x7007).await;
    let events = case.w.store.event_count();
    let first = case.w.impact(OWNER, case.session).await;
    case.w
        .send(OWNER, 0x7007, delete(case.m))
        .await
        .expect("the same command again");
    case.w
        .send(ADMIN, 0x7008, delete(case.m))
        .await
        .unwrap_or_else(|_| panic!("the registrant's request in progress is not re-decided"));
    assert_eq!(case.w.store.event_count(), events);
    let again = case.w.impact(OWNER, case.session).await;
    assert_eq!(first.withheld(), again.withheld());
    // A new version cannot bring the copies back: the original stays blocked.
    assert!(case
        .w
        .send(
            OWNER,
            0x7009,
            WorkbenchActionWire::ReviseMaterial {
                material_id: case.m,
                version: 2,
                filename: "memo.md".into(),
                body: "New text".into(),
                reason: "Edit".into(),
                attachment: None,
                interpretation: None,
                position: None,
            }
        )
        .await
        .is_err());
    assert_eq!(
        case.w.impact(OWNER, case.session).await.withheld(),
        first.withheld()
    );
}

struct CountingModel {
    calls: AtomicUsize,
}

#[async_trait]
impl ModelPort for CountingModel {
    async fn answer(&self, _: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        let mut answer = ModelAnswer::withheld();
        answer.stale.clear();
        answer.evidence = vec!["A fresh summary".into()];
        Ok(answer)
    }
}

fn ports<'a>(w: &'a World, model: &'a dyn ModelPort) -> AiSessionModelPorts<'a> {
    AiSessionModelPorts {
        commit: w.store.as_ref(),
        reader: w.store.as_ref(),
        workbench: w.store.as_ref(),
        content: w.store.as_ref(),
        model,
        ids: &w.ids,
        clock: &w.clock,
    }
}

fn summarize(
    session: Uuid,
    command: u128,
    turns: Vec<Uuid>,
    materials: Vec<Uuid>,
) -> ComposeSummaryRequest<'static> {
    ComposeSummaryRequest {
        answer_language: ideapot_application::AnswerLanguage::English,
        session_id: session,
        command_id: id(command),
        turn_ids: turns,
        material_ids: materials,
        model_id: "gpt-6-luna",
        input_budget: Some(12_000),
    }
}

#[tokio::test]
async fn a_summary_over_a_copy_or_the_original_is_refused_without_a_model_call_and_another_is_not_a_copy(
) {
    let case = Case::new().await;
    case.w.approve().await;
    case.request(OWNER, 0x700a).await;
    let model = CountingModel {
        calls: AtomicUsize::new(0),
    };
    let events = case.w.store.event_count();
    for (command, turns, materials) in [
        (0x7101, vec![case.a.answer.content_id], vec![]),
        (0x7102, vec![case.a_title.answer.content_id], vec![]),
        (0x7103, vec![], vec![case.m]),
    ] {
        let result = compose_summary(
            &ports(&case.w, &model),
            &person(OWNER),
            summarize(case.session, command, turns, materials),
        )
        .await;
        assert!(result.is_err(), "{command:x}: {result:?}");
    }
    assert_eq!(
        model.calls.load(Ordering::SeqCst),
        0,
        "nothing reached the model"
    );
    assert_eq!(
        case.w.store.event_count(),
        events,
        "and nothing was recorded"
    );
    // The unrelated answer and the unrelated material still summarise, and
    // what that makes is not a copy of the original.
    let fresh = compose_summary(
        &ports(&case.w, &model),
        &person(OWNER),
        summarize(
            case.session,
            0x7104,
            vec![case.u_turn.answer.content_id],
            vec![case.u],
        ),
    )
    .await
    .expect("an unrelated summary is made");
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert!(fresh.answer.is_some());
    let impact = case.w.impact(OWNER, case.session).await;
    let view = case.w.view(case.session).await;
    let newest = view.summaries.last().unwrap();
    assert!(!impact.withholds(newest.output.content_id));
    assert!(case.copies().iter().all(|copy| impact.withholds(*copy)));
}

/// Asks for the deletion of `material` the first time the model is called, as
/// a request that arrived while the model ran.
struct RequestingModel {
    world: Arc<World>,
    material: Uuid,
    by: u128,
    fired: AtomicUsize,
    calls: AtomicUsize,
}

#[async_trait]
impl ModelPort for RequestingModel {
    async fn answer(&self, _: ModelRequest) -> Result<ModelAnswer, ModelError> {
        self.calls.fetch_add(1, Ordering::SeqCst);
        if self.fired.fetch_add(1, Ordering::SeqCst) == 0 {
            self.world
                .send(self.by, 0x7aaa, delete(self.material))
                .await
                .expect("the request commits during the model call");
        }
        let mut answer = ModelAnswer::withheld();
        answer.stale.clear();
        answer.evidence = vec!["A summary written during a request".into()];
        Ok(answer)
    }
}

#[tokio::test]
async fn a_request_that_lands_during_the_model_call_wins_over_the_summary() {
    // The original is only its registrant's to see, so the summary's owner has
    // no stream of it to pin; a copy of it already sits in their session.
    let w = Arc::new(World::new().await);
    let m = w.register(MEMBER, "Only me", "Private original").await;
    let mut session = w.session(OWNER, 1);
    let copy = session
        .turn(1, "A copy the owner kept", used(vec![w.body(m, 1)]))
        .await;
    let fine = session
        .turn(2, "A fine answer", used(vec![reference(0x7777)]))
        .await;
    let session_id = session.id;
    w.approve().await;
    // The copy is not withheld yet, so it may be selected; the request wins
    // while the model runs.
    let model = RequestingModel {
        world: w.clone(),
        material: m,
        by: MEMBER,
        fired: AtomicUsize::new(0),
        calls: AtomicUsize::new(0),
    };
    let events = w.store.event_count();
    let result = compose_summary(
        &ports(&w, &model),
        &person(OWNER),
        summarize(session_id, 0x7201, vec![copy.answer.content_id], vec![]),
    )
    .await;
    assert_eq!(
        result,
        Err(AiSessionCommandError::CallConflict),
        "the model ran and was charged; its answer is never recorded"
    );
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert!(w.store.event_count() > events);
    let view = w.view(session_id).await;
    assert!(view.summaries.is_empty(), "no summary exists");
    let impact = w.impact(OWNER, session_id).await;
    assert!(impact.withholds(copy.answer.content_id));
    assert!(!impact.withholds(fine.answer.content_id));
}

/// B's private copy and the same private output made from something else give
/// every other member the same bytes.
async fn others_read(w: &World, viewer: u128) -> Vec<String> {
    let service = TopicWorkbenchService::new(
        w.store.clone(),
        w.store.clone(),
        w.store.clone(),
        Arc::new(FakeClock::new(2_000)),
    );
    let sharing = w.sharing();
    vec![
        serde_json::to_string(&service.read(id(viewer), w.topic).await.unwrap()).unwrap(),
        serde_json::to_string(&sharing.received(id(viewer), w.topic).await.unwrap()).unwrap(),
        serde_json::to_string(&sharing.own_shares(id(viewer), w.topic).await.unwrap()).unwrap(),
    ]
}

async fn only_me_world(dependent: bool) -> (World, Uuid, Uuid) {
    let w = World::new().await;
    w.designate_admin(ADMIN).await;
    let m = w.register(MEMBER, "Topic members", "Shared original").await;
    let other = w
        .register(MEMBER, "Topic members", "Another original")
        .await;
    let source = if dependent { m } else { other };
    let body = w.body(source, 1);
    let mut session = w.session(MEMBER, 2);
    session.turn(1, "B's private copy", used(vec![body])).await;
    session
        .summary(
            2,
            "B's private summary",
            vec![],
            vec![(source, 1)],
            used(vec![]),
        )
        .await;
    let session_id = session.id;
    (w, m, session_id)
}

#[tokio::test]
async fn another_members_private_copy_changes_nothing_anyone_else_reads() {
    let (with, m, session) = only_me_world(true).await;
    let (without, m2, _) = only_me_world(false).await;
    for (w, material) in [(&with, m), (&without, m2)] {
        w.send(ADMIN, 0x7301, delete(material))
            .await
            .expect("the administrator asks");
    }
    for viewer in [ADMIN, OWNER] {
        assert_eq!(
            others_read(&with, viewer).await,
            others_read(&without, viewer).await,
            "viewer {viewer}: the bytes do not tell whether a private copy depends on it"
        );
    }
    assert_eq!(
        with.store.event_count(),
        without.store.event_count(),
        "no extra write for the copy"
    );
    // B alone sees the reason, and the removal list shows it to B and to nobody else.
    let b = with.impact(MEMBER, session).await;
    assert_eq!(b.withheld().len(), 2);
    let snapshot = with.snapshot().await;
    let targets = RemovalTargets::trace(&snapshot, with.store.as_ref(), with.request_event(m))
        .await
        .unwrap()
        .unwrap();
    let outputs = |viewer: u128| {
        targets
            .visible_to(id(viewer))
            .iter()
            .filter(|target| target.kind == RemovalKind::AiOutput)
            .count()
    };
    assert_eq!((outputs(MEMBER), outputs(ADMIN), outputs(OWNER)), (2, 0, 0));
}

impl World {
    /// Registers a material the way a stored event says it was, so a file or
    /// an offline record needs no upload or extraction.
    async fn register_stored(
        &self,
        number: u128,
        attachment: Option<MaterialAttachment>,
        offline: Option<OfflineRecord>,
    ) -> Uuid {
        let material = id(0xA000 + number);
        let base = 0xA100 + number * 10;
        let mut writes = vec![
            ContentWrite {
                reference: reference(base + 1),
                body: format!("Title {number}"),
            },
            ContentWrite {
                reference: reference(base + 2),
                body: format!("Text of {number}"),
            },
        ];
        if offline.is_some() {
            writes.push(ContentWrite {
                reference: reference(base + 3),
                body: "junho (owner), jimin (product)".into(),
            });
        }
        self.append(
            material,
            0,
            OWNER,
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                material_id: material,
                topic_id: self.topic,
                title: reference(base + 1),
                body: reference(base + 2),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: MaterialAudience::TopicMembers,
                registered_by: id(OWNER),
                attachment,
                offline,
                connector: None,
            }),
            writes,
        )
        .await;
        material
    }
}

fn original(
    channel: InputChannel,
    media_type: &str,
    extraction: ExtractionState,
) -> MaterialAttachment {
    MaterialAttachment {
        channel,
        blob: BlobRef::of(BlobKey(id(0xB10B)), b"original bytes"),
        media_type: media_type.into(),
        extraction,
        extraction_issue: (extraction == ExtractionState::Unconfirmed)
            .then_some(ExtractionIssue::ContributorInterpretation),
    }
}

#[tokio::test]
async fn a_file_an_image_and_an_offline_record_are_accepted_and_each_copy_is_listed_by_kind() {
    let w = World::new().await;
    let pdf = w
        .register_stored(
            1,
            Some(original(
                InputChannel::Pdf,
                PDF_MEDIA_TYPE,
                ExtractionState::Extracted,
            )),
            None,
        )
        .await;
    let image = w
        .register_stored(
            2,
            Some(original(
                InputChannel::Image,
                "image/png",
                ExtractionState::Unconfirmed,
            )),
            None,
        )
        .await;
    let record = w
        .register_stored(
            3,
            None,
            Some(OfflineRecord {
                kind: OfflineKind::Record,
                participation_context: reference(0xA100 + 3 * 10 + 3),
            }),
        )
        .await;
    let service = TopicWorkbenchService::new(
        w.store.clone(),
        w.store.clone(),
        w.store.clone(),
        Arc::new(FakeClock::new(2_000)),
    );
    for (command, material) in [(0x7401, pdf), (0x7402, image), (0x7403, record)] {
        assert!(matches!(
            service
                .material_read(id(OWNER), w.topic, material, None)
                .await,
            Ok(MaterialReadWire::Available(_))
        ));
        w.send(OWNER, command, delete(material))
            .await
            .expect("a file and an offline record are accepted");
        assert_eq!(
            service
                .material_read(id(OWNER), w.topic, material, None)
                .await,
            Ok(MaterialReadWire::Pending {
                material_id: material
            }),
            "the extracted text, the interpretation and the participation context stay closed"
        );
        assert_eq!(
            service
                .material_read(id(MEMBER), w.topic, material, None)
                .await,
            Err(WorkbenchError::NotFound)
        );
    }
    let snapshot = w.snapshot().await;
    let listed = |material: Uuid| {
        let snapshot = &snapshot;
        let w = &w;
        async move {
            RemovalTargets::trace(snapshot, w.store.as_ref(), w.request_event(material))
                .await
                .unwrap()
                .unwrap()
                .targets()
                .iter()
                .map(|target| (target.kind, target.material_version, target.blob.is_some()))
                .collect::<Vec<_>>()
        }
    };
    assert_eq!(
        listed(pdf).await,
        vec![
            (RemovalKind::OriginalBlob, 1, true),
            (RemovalKind::ExtractedText, 1, false)
        ]
    );
    assert_eq!(
        listed(image).await,
        vec![
            (RemovalKind::OriginalBlob, 1, true),
            (RemovalKind::ImageInterpretation, 1, false)
        ]
    );
    assert_eq!(
        listed(record).await,
        vec![(RemovalKind::OfflineContribution, 1, false)]
    );
    let targets = RemovalTargets::trace(&snapshot, w.store.as_ref(), w.request_event(record))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        targets.targets()[0].content,
        vec![
            w.title(record),
            w.body(record, 1),
            reference(0xA100 + 3 * 10 + 3)
        ],
        "the title, the record's text and the participation context"
    );
}

#[tokio::test]
async fn an_output_made_from_a_files_extracted_text_or_a_participation_context_is_a_copy() {
    let w = World::new().await;
    let pdf = w
        .register_stored(
            1,
            Some(original(
                InputChannel::Pdf,
                PDF_MEDIA_TYPE,
                ExtractionState::Extracted,
            )),
            None,
        )
        .await;
    let record = w
        .register_stored(
            3,
            None,
            Some(OfflineRecord {
                kind: OfflineKind::Record,
                participation_context: reference(0xA100 + 3 * 10 + 3),
            }),
        )
        .await;
    let mut session = w.session(OWNER, 1);
    let from_pdf = session
        .turn(1, "From the extracted text", used(vec![w.body(pdf, 1)]))
        .await;
    let from_context = session
        .turn(
            2,
            "From the context",
            used(vec![reference(0xA100 + 3 * 10 + 3)]),
        )
        .await;
    let other = session
        .turn(3, "Another", used(vec![reference(0x7777)]))
        .await;
    let session_id = session.id;
    w.send(OWNER, 0x7410, delete(pdf)).await.unwrap();
    let impact = w.impact(OWNER, session_id).await;
    assert!(impact.withholds(from_pdf.answer.content_id));
    assert!(!impact.withholds(from_context.answer.content_id));
    assert!(!impact.withholds(other.answer.content_id));
    w.send(OWNER, 0x7411, delete(record)).await.unwrap();
    let impact = w.impact(OWNER, session_id).await;
    assert!(impact.withholds(from_context.answer.content_id));
    assert!(!impact.withholds(other.answer.content_id));
}

#[tokio::test]
async fn a_requester_without_standing_still_gets_nothing_for_a_file() {
    let w = World::new().await;
    let pdf = w
        .register_stored(
            1,
            Some(original(
                InputChannel::Pdf,
                PDF_MEDIA_TYPE,
                ExtractionState::Extracted,
            )),
            None,
        )
        .await;
    let events = w.store.event_count();
    for (who, command) in [(MEMBER, 0x7420), (ADMIN, 0x7421), (0xbeef, 0x7422)] {
        assert_eq!(
            w.send(who, command, delete(pdf)).await,
            Err(WorkbenchError::NotFound),
            "reading is not enough, and the administrator named by no policy is not one"
        );
    }
    assert_eq!(w.store.event_count(), events);
    assert!(w.recorder.appended_effects().is_empty());
}

// ── Expert requests ─────────────────────────────────────────────────────────

fn expert_ports(w: &World) -> ExpertRequestPorts<'_> {
    ExpertRequestPorts {
        commit: w.store.as_ref(),
        reader: w.store.as_ref(),
        workbench: w.store.as_ref(),
        ids: &w.ids,
        clock: &w.clock,
    }
}

async fn turn_event(w: &World, session: Uuid, made: &Made) -> Uuid {
    w.view(session)
        .await
        .turns
        .iter()
        .find(|turn| turn.answer_ref.content_id == made.answer.content_id)
        .expect("the turn is recorded")
        .event_id
}

fn clarification(session: Uuid, command: u128, source: Uuid) -> ExpertClarificationRequest {
    ExpertClarificationRequest {
        session_id: session,
        command_id: id(command),
        recipient_id: id(MEMBER),
        source_turn_id: source,
        question: "Is this right?".into(),
        reason: "I need a second opinion".into(),
    }
}

#[tokio::test]
async fn a_withheld_dependent_copy_is_neither_asked_about_nor_sent_to_an_expert() {
    let case = Case::new().await;
    handle_membership(
        case.w.store.as_ref(),
        case.w.store.clone(),
        &case.w.ids,
        &case.w.clock,
        &person(OWNER),
        MembershipRequest {
            command_id: case.w.ids.next_uuid(),
            topic_id: case.w.topic,
            member_id: id(MEMBER),
            action: MembershipAction::Relate {
                reason: "Knows the original".into(),
            },
        },
    )
    .await
    .unwrap();
    let copy = turn_event(&case.w, case.session, &case.a).await;
    let plain = turn_event(&case.w, case.session, &case.u_turn).await;
    // Recorded before the request, so there is something to send afterwards.
    let recorded = request_expert_clarification(
        &expert_ports(&case.w),
        &person(OWNER),
        clarification(case.session, 0x7301, copy),
    )
    .await
    .expect("a copy can be asked about before the request");
    case.request(OWNER, 0x7302).await;
    let events = case.w.store.event_count();

    let again = request_expert_clarification(
        &expert_ports(&case.w),
        &person(OWNER),
        clarification(case.session, 0x7303, copy),
    )
    .await;
    assert!(
        matches!(again, Err(AiSessionCommandError::Invalid(_))),
        "{again:?}"
    );
    let sent = dispatch_expert_request(
        &expert_ports(&case.w),
        &person(OWNER),
        ExpertRequestDispatchRequest {
            session_id: case.session,
            command_id: id(0x7304),
            request_id: recorded.request_id,
        },
    )
    .await;
    assert!(
        matches!(sent, Err(AiSessionCommandError::Invalid(_))),
        "{sent:?}"
    );
    assert_eq!(case.w.store.event_count(), events, "nothing was written");

    request_expert_clarification(
        &expert_ports(&case.w),
        &person(OWNER),
        clarification(case.session, 0x7305, plain),
    )
    .await
    .expect("an unrelated answer can still be asked about");
}

// ── Share confirmation race ─────────────────────────────────────────────────

/// Asks for the deletion of `material` right before the `at`-th snapshot read
/// of the confirmation (1 = the first, 2 = the re-read after selection).
struct RequestingReads {
    world: Arc<World>,
    material: Uuid,
    by: u128,
    at: usize,
    reads: AtomicUsize,
}

#[async_trait]
impl WorkbenchReadPort for RequestingReads {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        if self.reads.fetch_add(1, Ordering::SeqCst) + 1 == self.at {
            self.world
                .send(self.by, 0x7bbb, delete(self.material))
                .await
                .expect("the request commits during the confirmation");
        }
        self.world.store.workbench_snapshot(topic_id).await
    }
}

#[tokio::test]
async fn a_request_that_lands_between_selection_and_confirmation_wins_over_the_share() {
    // The original is only its registrant's to see, so the sharer's version
    // check has no stream of it: only the withheld check can catch the request.
    let w = Arc::new(World::new().await);
    let m = w.register(MEMBER, "Only me", "Private original").await;
    let mut session = w.session(OWNER, 1);
    let copy = session
        .turn(1, "A copy of M", used(vec![w.body(m, 1)]))
        .await;
    let session_id = session.id;
    let items = vec![ShareSelectionWire::Turn {
        session_id,
        turn_id: copy.answer.content_id,
    }];
    // The copy is not withheld yet, so it previews.
    let preview = w
        .sharing()
        .preview(
            id(OWNER),
            SharingPreviewRequestWire {
                topic_id: w.topic,
                items: items.clone(),
                recipients: vec![id(MEMBER)],
            },
        )
        .await
        .expect("the copy previews before the request");
    let hook = Arc::new(RequestingReads {
        world: w.clone(),
        material: m,
        by: MEMBER,
        at: 2,
        reads: AtomicUsize::new(0),
    });
    let confirmed = handle_share_items(
        ShareItemsPorts {
            commit: w.store.as_ref(),
            reads: hook.clone(),
            sessions: w.store.clone(),
            content: w.store.clone(),
            ids: &w.ids,
            clock: &w.clock,
        },
        &person(OWNER),
        ideapot_wire::sharing::ShareItemsWire {
            command_id: w.ids.next_uuid(),
            topic_id: w.topic,
            items,
            recipients: vec![id(MEMBER)],
            expected_versions: preview.expected_versions,
        },
    )
    .await;
    assert_eq!(confirmed, Err(SharingError::Conflict));
    assert_eq!(hook.reads.load(Ordering::SeqCst), 2, "the race fired");
    assert!(
        !w.store
            .events()
            .iter()
            .any(|recorded| matches!(recorded.event, DomainEvent::ItemShared(_))),
        "nothing was shared"
    );
}

// ── Hidden roots: a copy whose original only another member may read ────────
//
// The owner's old answer rests on a material the owner cannot read, so no
// stream the question or the summary pins covers it. A request to delete that
// material (the root) that lands while the prompt waits to be sent, after the
// last snapshot before admission, or after the last snapshot before the
// result commit, must still stop the call.

/// The text the model of these fixtures answers with; it is stored only by a
/// call that was recorded.
const FRESH_ANSWER: &str = "A fresh summary";

/// Where a landing request falls in a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Window {
    /// When the model wait is reported, before the pre-send snapshot.
    ModelWait,
    /// Right after the pre-send snapshot was read, before the admission commit.
    BeforeAdmission,
    /// Right after the Recording snapshot was read, before the result commit.
    BeforeCommit,
    /// Right after the admission commit returned, before the dispatch: the
    /// request is committed after the debit and before the provider is entered.
    AfterAdmission,
}

/// Runs `action` as the members' registrant in the planned window of a call,
/// once: the call is paced through its progress reports and its workbench
/// snapshot reads (1 = the first, 2 = the pre-send read, 3 = the Recording
/// read), and the read that triggers it returns the snapshot taken before.
struct Landing {
    world: Arc<World>,
    plan: Option<(Window, WorkbenchActionWire)>,
    fired: AtomicUsize,
    reads: AtomicUsize,
    /// How many leading snapshot reads are not counted: the answer command of
    /// an automatic question reads one snapshot of its own before its first
    /// provider step, which then counts its reads as 1, 2, 3 like any call.
    skip: usize,
}

impl Landing {
    fn in_window(&self, window: Window) -> bool {
        matches!(&self.plan, Some((planned, _)) if *planned == window)
    }

    async fn fire(&self) {
        if let Some((_, action)) = &self.plan {
            if self.fired.fetch_add(1, Ordering::SeqCst) == 0 {
                self.world
                    .send(MEMBER, 0x7c01, action.clone())
                    .await
                    .expect("the landing commits during the call");
            }
        }
    }
}

#[async_trait]
impl JobProgress for Landing {
    async fn entered(&self, _job: JobKindWire, stage: ProgressStageWire) {
        if stage == ProgressStageWire::ModelWait && self.in_window(Window::ModelWait) {
            self.fire().await;
        }
    }
}

#[async_trait]
impl WorkbenchReadPort for Landing {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        let snapshot = self.world.store.workbench_snapshot(topic_id).await;
        let read = (self.reads.fetch_add(1, Ordering::SeqCst) + 1).saturating_sub(self.skip);
        if (read == 2 && self.in_window(Window::BeforeAdmission))
            || (read == 3 && self.in_window(Window::BeforeCommit))
        {
            self.fire().await;
        }
        snapshot
    }
}

/// Commits through the store and, once, right after the model-call admission
/// commit returned (the window between the debit and the dispatch), lands the
/// request planned for [`Window::AfterAdmission`] or stops `stop_share`.
struct AfterAdmission {
    world: Arc<World>,
    landing: Arc<Landing>,
    stop_share: Option<Uuid>,
}

impl AfterAdmission {
    fn new(world: &Arc<World>, landing: &Arc<Landing>, stop_share: Option<Uuid>) -> Self {
        Self {
            world: world.clone(),
            landing: landing.clone(),
            stop_share,
        }
    }
}

#[async_trait]
impl CommitPort for AfterAdmission {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.world.store.acquire_command_guard(key).await
    }

    async fn verify_snapshot(
        &self,
        topic_guard: Option<&TopicSnapshotGuard>,
        expected_versions: &[ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.world
            .store
            .verify_snapshot(topic_guard, expected_versions)
            .await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError> {
        self.world
            .store
            .lookup_idempotent(key, request_digest)
            .await
    }

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
        let admission = batch.events.iter().any(|recorded| {
            matches!(
                recorded.event,
                DomainEvent::AiSession(AiSessionEvent::ModelCallAdmitted(_))
            )
        });
        let receipt = self.world.store.commit(batch).await?;
        if admission && self.landing.fired.load(Ordering::SeqCst) == 0 {
            if self.landing.in_window(Window::AfterAdmission) {
                self.landing.fire().await;
            } else if let Some(share) = self.stop_share {
                self.landing.fired.fetch_add(1, Ordering::SeqCst);
                stop_share(&self.world, share).await;
            }
        }
        Ok(receipt)
    }
}

/// `material` (registered by the other member for themselves alone) shared
/// with the owner; the id of the share.
async fn share_material_to_owner(w: &World, material: Uuid) -> Uuid {
    let items = vec![ShareSelectionWire::Material {
        material_id: material,
    }];
    let preview = w
        .sharing()
        .preview(
            id(MEMBER),
            SharingPreviewRequestWire {
                topic_id: w.topic,
                items: items.clone(),
                recipients: vec![id(OWNER)],
            },
        )
        .await
        .unwrap();
    handle_share_items(
        ShareItemsPorts {
            commit: w.store.as_ref(),
            reads: w.store.clone(),
            sessions: w.store.clone(),
            content: w.store.clone(),
            ids: &w.ids,
            clock: &w.clock,
        },
        &person(MEMBER),
        ideapot_wire::sharing::ShareItemsWire {
            command_id: w.ids.next_uuid(),
            topic_id: w.topic,
            items,
            recipients: vec![id(OWNER)],
            expected_versions: preview.expected_versions,
        },
    )
    .await
    .unwrap()
    .remove(0)
}

/// The sharer stops `share`.
async fn stop_share(w: &World, share: Uuid) {
    handle_stop_sharing(
        StopSharingPorts {
            commit: w.store.as_ref(),
            reads: w.store.clone(),
            ids: &w.ids,
            clock: &w.clock,
        },
        &person(MEMBER),
        ideapot_wire::sharing::StopSharingWire {
            command_id: w.ids.next_uuid(),
            topic_id: w.topic,
            share_id: share,
        },
    )
    .await
    .expect("the share stops during the call");
}

fn revision(material: Uuid) -> WorkbenchActionWire {
    WorkbenchActionWire::ReviseMaterial {
        material_id: material,
        version: 1,
        filename: "memo.md".into(),
        body: "Revised text".into(),
        reason: "Edit".into(),
        attachment: None,
        interpretation: None,
        position: None,
    }
}

/// What one call did: its result, how often the provider was entered, how
/// many events the ledger held before it, and how often the landing fired.
struct Outcome {
    result: Result<AiSessionResult, AiSessionCommandError>,
    calls: usize,
    events_before: usize,
    fired: usize,
}

/// The owner's session holds one answer made from `m`, a material only
/// another member may read; `u` is another material of that member that no
/// answer of the session rests on.
struct HiddenRoot {
    w: Arc<World>,
    m: Uuid,
    u: Uuid,
    session_id: Uuid,
    copy: Made,
}

impl HiddenRoot {
    async fn new() -> Self {
        Self::build(true).await
    }

    /// The same session, but its one answer records inputs that name no
    /// material, so it has no root.
    async fn without_roots() -> Self {
        Self::build(false).await
    }

    async fn build(rooted: bool) -> Self {
        let w = Arc::new(World::new().await);
        let m = w.register(MEMBER, "Only me", "Private original M").await;
        let u = w.register(MEMBER, "Only me", "Private original U").await;
        let (session_id, copy) = {
            let mut session = w.session(OWNER, 1);
            let copy = session
                .turn(
                    1,
                    "A copy the owner kept",
                    used(if rooted {
                        vec![w.body(m, 1)]
                    } else {
                        Vec::new()
                    }),
                )
                .await;
            (session.id, copy)
        };
        w.approve().await;
        Self {
            w,
            m,
            u,
            session_id,
            copy,
        }
    }

    /// What lands in the control runs: a request or revision that must not
    /// fail a call, each named for the failure message.
    fn harmless(&self) -> Vec<(&'static str, WorkbenchActionWire)> {
        vec![
            ("an unrelated material is requested", delete(self.u)),
            ("an unrelated material is revised", revision(self.u)),
            ("the root is only revised", revision(self.m)),
        ]
    }

    /// An objection of the owner to the owner's own claim, which cites a
    /// material every member reads: selectable in a question, and no root of
    /// the session.
    async fn objection(&self) -> Uuid {
        let evidence = self
            .w
            .register(OWNER, "Topic members", "Shared evidence")
            .await;
        let claim = self
            .w
            .command(
                OWNER,
                WorkbenchActionWire::RecordClaim {
                    body: "Claim".into(),
                    form: "Insight".into(),
                    state: "Verified fact".into(),
                    evidence: vec![MaterialCitationWire {
                        material_id: evidence,
                        version: 1,
                    }],
                    condition: None,
                    scope: Some("This topic".into()),
                    review_result: Some("Reviewed source".into()),
                    interprets: Vec::new(),
                },
            )
            .await;
        self.w
            .command(
                OWNER,
                WorkbenchActionWire::RaiseObjection {
                    claim_id: claim,
                    version: 1,
                    cited_evidence: None,
                    reason: "The judgment needs correction".into(),
                },
            )
            .await
    }

    fn landing(&self, plan: Option<(Window, WorkbenchActionWire)>) -> Arc<Landing> {
        Arc::new(Landing {
            world: self.w.clone(),
            plan,
            fired: AtomicUsize::new(0),
            reads: AtomicUsize::new(0),
            skip: 0,
        })
    }

    async fn question(&self, plan: Option<(Window, WorkbenchActionWire)>) -> Outcome {
        self.question_about(None, plan).await
    }

    /// A question that selects `objection` when there is one.
    async fn question_about(
        &self,
        objection: Option<Uuid>,
        plan: Option<(Window, WorkbenchActionWire)>,
    ) -> Outcome {
        self.question_with(objection, plan, None).await
    }

    /// [`HiddenRoot::question_about`] that also stops `stop_share` right after
    /// the admission.
    async fn question_with(
        &self,
        objection: Option<Uuid>,
        plan: Option<(Window, WorkbenchActionWire)>,
        stop_share: Option<Uuid>,
    ) -> Outcome {
        let landing = self.landing(plan);
        let hook = AfterAdmission::new(&self.w, &landing, stop_share);
        let model = CountingModel {
            calls: AtomicUsize::new(0),
        };
        let events_before = self.w.store.event_count();
        let result = ask_question_with_progress(
            &AiSessionModelPorts {
                commit: &hook,
                workbench: &*landing,
                ..ports(&self.w, &model)
            },
            &person(OWNER),
            AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: self.session_id,
                command_id: id(0x7d01),
                question: "What follows from the earlier answer?".into(),
                objection_id: objection,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12_000),
            },
            &*landing,
        )
        .await;
        Outcome {
            result,
            calls: model.calls.load(Ordering::SeqCst),
            events_before,
            fired: landing.fired.load(Ordering::SeqCst),
        }
    }

    async fn summary(&self, plan: Option<(Window, WorkbenchActionWire)>) -> Outcome {
        self.summary_with(plan, None, vec![]).await
    }

    /// [`HiddenRoot::summary`] over `materials` that also stops `stop_share`
    /// right after the admission.
    async fn summary_with(
        &self,
        plan: Option<(Window, WorkbenchActionWire)>,
        stop_share: Option<Uuid>,
        materials: Vec<Uuid>,
    ) -> Outcome {
        let landing = self.landing(plan);
        let hook = AfterAdmission::new(&self.w, &landing, stop_share);
        let model = CountingModel {
            calls: AtomicUsize::new(0),
        };
        let events_before = self.w.store.event_count();
        let result = compose_summary_with_progress(
            &AiSessionModelPorts {
                commit: &hook,
                workbench: &*landing,
                ..ports(&self.w, &model)
            },
            &person(OWNER),
            summarize(
                self.session_id,
                0x7d02,
                vec![self.copy.answer.content_id],
                materials,
            ),
            &*landing,
        )
        .await;
        Outcome {
            result,
            calls: model.calls.load(Ordering::SeqCst),
            events_before,
            fired: landing.fired.load(Ordering::SeqCst),
        }
    }

    /// A call refused before admission recorded nothing of its own: whatever
    /// the ledger gained since `events_before` is a deletion request, so no
    /// debit and no output.
    fn assert_not_admitted(&self, events_before: usize, what: &str) {
        let events = self.w.store.events();
        assert!(
            events[events_before..].iter().all(|recorded| matches!(
                recorded.event,
                DomainEvent::MaterialDeletionRequested(_)
            )),
            "{what}: the call recorded an event of its own"
        );
    }

    /// Nothing of a refused call is stored: no answer or summary text, no
    /// receipt of either command, and the session still holds its one turn
    /// and no summary.
    async fn assert_nothing_recorded(&self, what: &str) {
        assert!(
            self.w.store.holders_of(FRESH_ANSWER).is_empty(),
            "{what}: the model's text is stored somewhere"
        );
        assert!(
            self.w.store.answer_receipts().is_empty(),
            "{what}: a result receipt exists"
        );
        let view = self.w.view(self.session_id).await;
        assert_eq!(view.turns.len(), 1, "{what}: a turn was added");
        assert!(view.summaries.is_empty(), "{what}: a summary was added");
    }
}

#[tokio::test]
async fn hidden_root_a_deletion_at_model_wait_stops_the_question_before_the_provider() {
    let f = HiddenRoot::new().await;
    let outcome = f.question(Some((Window::ModelWait, delete(f.m)))).await;
    assert_eq!(outcome.fired, 1, "the request landed at the model wait");
    assert_eq!(
        outcome.result,
        Err(AiSessionCommandError::Conflict),
        "refused before admission, so not charged"
    );
    assert_eq!(outcome.calls, 0, "the provider was never entered");
    // The request itself is the only new event: no debit, no answer.
    f.assert_not_admitted(outcome.events_before, "question at the model wait");
    f.assert_nothing_recorded("question at the model wait")
        .await;
}

#[tokio::test]
async fn hidden_root_a_deletion_at_model_wait_stops_the_summary_before_the_provider() {
    let f = HiddenRoot::new().await;
    let outcome = f.summary(Some((Window::ModelWait, delete(f.m)))).await;
    assert_eq!(outcome.fired, 1);
    assert_eq!(outcome.result, Err(AiSessionCommandError::Conflict));
    assert_eq!(outcome.calls, 0);
    f.assert_not_admitted(outcome.events_before, "summary at the model wait");
    f.assert_nothing_recorded("summary at the model wait").await;
}

#[tokio::test]
async fn hidden_root_a_deletion_after_the_pre_send_snapshot_refuses_the_question() {
    let f = HiddenRoot::new().await;
    let outcome = f
        .question(Some((Window::BeforeAdmission, delete(f.m))))
        .await;
    assert_eq!(outcome.fired, 1, "the request landed after the snapshot");
    assert_eq!(
        outcome.result,
        Err(AiSessionCommandError::Conflict),
        "the admission commit refuses atomically"
    );
    assert_eq!(outcome.calls, 0, "the provider was never entered");
    f.assert_not_admitted(outcome.events_before, "question before admission");
    f.assert_nothing_recorded("question before admission").await;
}

#[tokio::test]
async fn hidden_root_a_deletion_after_the_pre_send_snapshot_refuses_the_summary() {
    let f = HiddenRoot::new().await;
    let outcome = f
        .summary(Some((Window::BeforeAdmission, delete(f.m))))
        .await;
    assert_eq!(outcome.fired, 1);
    assert_eq!(outcome.result, Err(AiSessionCommandError::Conflict));
    assert_eq!(outcome.calls, 0);
    f.assert_not_admitted(outcome.events_before, "summary before admission");
    f.assert_nothing_recorded("summary before admission").await;
}

#[tokio::test]
async fn hidden_root_a_deletion_before_the_summary_commit_leaves_no_summary() {
    let f = HiddenRoot::new().await;
    let outcome = f.summary(Some((Window::BeforeCommit, delete(f.m)))).await;
    assert_eq!(
        outcome.fired, 1,
        "the request landed after the last snapshot"
    );
    assert_eq!(
        outcome.result,
        Err(AiSessionCommandError::CallConflict),
        "the model ran and was charged; its answer is never recorded"
    );
    assert_eq!(outcome.calls, 1);
    f.assert_nothing_recorded("summary before the commit").await;
}

#[tokio::test]
async fn hidden_root_a_deletion_before_the_question_commit_leaves_no_answer() {
    let f = HiddenRoot::new().await;
    let outcome = f.question(Some((Window::BeforeCommit, delete(f.m)))).await;
    assert_eq!(outcome.fired, 1);
    assert_eq!(outcome.result, Err(AiSessionCommandError::CallConflict));
    assert_eq!(outcome.calls, 1);
    f.assert_nothing_recorded("question before the commit")
        .await;
}

#[tokio::test]
async fn hidden_root_a_deletion_during_the_question_model_call_leaves_no_answer() {
    let f = HiddenRoot::new().await;
    let model = RequestingModel {
        world: f.w.clone(),
        material: f.m,
        by: MEMBER,
        fired: AtomicUsize::new(0),
        calls: AtomicUsize::new(0),
    };
    let result = ask_question(
        &ports(&f.w, &model),
        &person(OWNER),
        AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: f.session_id,
            command_id: id(0x7d03),
            question: "What follows from the earlier answer?".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12_000),
        },
    )
    .await;
    assert_eq!(result, Err(AiSessionCommandError::CallConflict));
    assert_eq!(model.calls.load(Ordering::SeqCst), 1);
    assert!(f.w.store.answer_receipts().is_empty());
    assert!(f
        .w
        .store
        .holders_of("A summary written during a request")
        .is_empty());
    assert_eq!(f.w.view(f.session_id).await.turns.len(), 1);
}

#[tokio::test]
async fn hidden_root_calls_that_nothing_requested_answer_normally() {
    let f = HiddenRoot::new().await;
    let asked = f.question(None).await;
    assert_eq!((asked.fired, asked.calls), (0, 1));
    assert!(asked.result.unwrap().answer.is_some());
    let g = HiddenRoot::new().await;
    let summarized = g.summary(None).await;
    assert_eq!((summarized.fired, summarized.calls), (0, 1));
    assert!(summarized.result.unwrap().answer.is_some());
    assert_eq!(g.w.view(g.session_id).await.summaries.len(), 1);
}

#[tokio::test]
async fn hidden_root_a_deletion_stops_a_question_that_selects_an_objection() {
    // The objection question pins its guard with material grants, the
    // approval and the roots, so the fence must hold there too.
    let f = HiddenRoot::new().await;
    let objection = f.objection().await;
    let control = f.question_about(Some(objection), None).await;
    assert_eq!((control.fired, control.calls), (0, 1));
    assert!(
        control
            .result
            .expect("the objection question is valid")
            .answer
            .is_some(),
        "without a request the objection question answers"
    );

    for window in [
        Window::ModelWait,
        Window::BeforeAdmission,
        Window::BeforeCommit,
    ] {
        let f = HiddenRoot::new().await;
        let objection = f.objection().await;
        let outcome = f
            .question_about(Some(objection), Some((window, delete(f.m))))
            .await;
        let what = format!("objection question, {window:?}");
        assert_eq!(outcome.fired, 1, "{what}: the request landed");
        if window == Window::BeforeCommit {
            assert_eq!(
                outcome.result,
                Err(AiSessionCommandError::CallConflict),
                "{what}: the model ran and was charged, its answer is not recorded"
            );
            assert_eq!(outcome.calls, 1, "{what}");
        } else {
            assert_eq!(
                outcome.result,
                Err(AiSessionCommandError::Conflict),
                "{what}: refused before admission"
            );
            assert_eq!(outcome.calls, 0, "{what}: the provider was never entered");
            f.assert_not_admitted(outcome.events_before, &what);
        }
        f.assert_nothing_recorded(&what).await;
    }
}

#[tokio::test]
async fn hidden_root_a_turn_that_names_no_material_is_fenced_by_no_request() {
    for window in [
        Window::ModelWait,
        Window::BeforeAdmission,
        Window::BeforeCommit,
    ] {
        let f = HiddenRoot::without_roots().await;
        let asked = f.question(Some((window, delete(f.u)))).await;
        assert_eq!(asked.fired, 1, "question, {window:?}: it landed");
        assert_eq!(asked.calls, 1, "question, {window:?}");
        let result = asked
            .result
            .unwrap_or_else(|error| panic!("question, {window:?}: {error}"));
        assert!(result.answer.is_some(), "question, {window:?}");

        let g = HiddenRoot::without_roots().await;
        let summarized = g.summary(Some((window, delete(g.u)))).await;
        assert_eq!(summarized.fired, 1, "summary, {window:?}: it landed");
        assert_eq!(summarized.calls, 1, "summary, {window:?}");
        let result = summarized
            .result
            .unwrap_or_else(|error| panic!("summary, {window:?}: {error}"));
        assert!(result.answer.is_some(), "summary, {window:?}");
        assert_eq!(
            g.w.view(g.session_id).await.summaries.len(),
            1,
            "summary, {window:?}: it was recorded"
        );
    }
}

#[tokio::test]
async fn hidden_root_an_unrelated_or_only_revised_material_fails_neither_call() {
    for window in [
        Window::ModelWait,
        Window::BeforeAdmission,
        Window::BeforeCommit,
    ] {
        for index in 0..3 {
            let f = HiddenRoot::new().await;
            let (what, action) = f.harmless().remove(index);
            let asked = f.question(Some((window, action))).await;
            assert_eq!(asked.fired, 1, "question, {window:?}, {what}: it landed");
            assert_eq!(asked.calls, 1, "question, {window:?}, {what}");
            let result = asked
                .result
                .unwrap_or_else(|error| panic!("question, {window:?}, {what}: {error}"));
            assert!(result.answer.is_some(), "question, {window:?}, {what}");

            let g = HiddenRoot::new().await;
            let (what, action) = g.harmless().remove(index);
            let summarized = g.summary(Some((window, action))).await;
            assert_eq!(
                summarized.fired, 1,
                "summary, {window:?}, {what}: it landed"
            );
            assert_eq!(summarized.calls, 1, "summary, {window:?}, {what}");
            let result = summarized
                .result
                .unwrap_or_else(|error| panic!("summary, {window:?}, {what}: {error}"));
            assert!(result.answer.is_some(), "summary, {window:?}, {what}");
            assert_eq!(
                g.w.view(g.session_id).await.summaries.len(),
                1,
                "summary, {window:?}, {what}: it was recorded"
            );
        }
    }
}

// ── The four other model-call services (8.36) ───────────────────────────
//
// What each prompt is made of, which settles what a request for an original
// has to stop:
// - claim draft: the bodies of the originals the owner selects, all readable
//   by the owner, and nothing earlier. A direct root, pinned by stream
//   version; an original the owner cannot read cannot be selected.
// - breadth and depth check: the title of every original the owner may read
//   and the claim records. A direct root (the titles), pinned by stream
//   version; the title of an original the owner cannot read is never listed.
// - wording clarification: the stored decision wording and the premise
//   claims, no original text and no earlier output. The only recorded tie to
//   an original is the lineage event of a cited original that was revised
//   after the claim cited it.
// - automatic question: the topic, the claim and invariant records and the
//   run's own earlier exchanges. Claim-cited originals the owner may read
//   are pinned by stream version; one the owner cannot read adds nothing.

/// The three windows a request can land in.
const WINDOWS: [Window; 3] = [
    Window::ModelWait,
    Window::BeforeAdmission,
    Window::BeforeCommit,
];

/// The original every prompt is traced to, the one only its registrant may
/// read, and a readable one no prompt of the service is made from.
const VISIBLE_TEXT: &str = "Visible original M text";
const HIDDEN_TEXT: &str = "Hidden original H text";
const UNRELATED_TEXT: &str = "Unrelated visible original U text";
const REVISED_TEXT: &str = "Revised visible original text";

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum OtherService {
    ClaimDraft,
    BreadthDepth,
    Wording,
    Automatic,
}

/// A provider that answers every purpose with a structured answer that is
/// valid for it, each carrying `FRESH_ANSWER`, and keeps what it was sent.
struct AnyModel {
    sent: std::sync::Mutex<Vec<ModelRequest>>,
}

impl AnyModel {
    fn new() -> Self {
        Self {
            sent: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn calls(&self) -> usize {
        self.sent.lock().unwrap().len()
    }

    /// Everything the provider was sent, instructions and data.
    fn prompt(&self) -> String {
        let sent = self.sent.lock().unwrap();
        let parts: Vec<String> = sent
            .iter()
            .map(|request| format!("{}\n{}", request.instructions, request.data))
            .collect();
        parts.join("\n")
    }
}

#[async_trait]
impl ModelPort for AnyModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let number = {
            let mut sent = self.sent.lock().unwrap();
            sent.push(request);
            sent.len()
        };
        let mut answer = ModelAnswer::withheld();
        answer.stale.clear();
        answer.evidence = vec![FRESH_ANSWER.into()];
        answer.coverage = vec![CoverageFinding {
            requested_area: Some(1),
            label: format!("{FRESH_ANSWER}: area"),
            level: CoverageLevel::Missing,
            note: FRESH_ANSWER.into(),
        }];
        answer.claim_draft = Some(ClaimDraftModelProposal {
            body: format!("{FRESH_ANSWER}: claim"),
            citations: vec![ClaimDraftModelCitation {
                source: 1,
                excerpt: "Visible original M".into(),
            }],
        });
        answer.clarification = Some(WordingClarificationProposal {
            wording: format!("{FRESH_ANSWER}: clearer wording"),
            conditions: String::new(),
            uncertainty: String::new(),
            change_points: vec![MeaningChangePoint {
                field: ClarifiedField::Wording,
                point: format!("{FRESH_ANSWER}: the wording changes"),
            }],
        });
        answer.automatic_question = Some(AutomaticModelQuestion {
            question: format!("{FRESH_ANSWER}: what is still open at call {number}?"),
            reason: format!("{FRESH_ANSWER}: reason {number}"),
            sufficient_evidence: Vec::new(),
        });
        answer.automatic_review = Some(AutomaticAnswerReview {
            settled: vec![format!("{FRESH_ANSWER}: settled")],
            open: Vec::new(),
        });
        Ok(answer)
    }
}

/// `AnyModel` whose answer also carries `PQ_ROOTED_CLAIM` in its evidence when
/// the request it was sent carries it, so the stored text shows whether the
/// claim reached the provider.
struct EchoingModel {
    inner: AnyModel,
}

impl EchoingModel {
    fn new() -> Self {
        Self {
            inner: AnyModel::new(),
        }
    }

    fn calls(&self) -> usize {
        self.inner.calls()
    }

    fn prompt(&self) -> String {
        self.inner.prompt()
    }
}

#[async_trait]
impl ModelPort for EchoingModel {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        let echoes = request.instructions.contains(PQ_ROOTED_CLAIM)
            || request.data.contains(PQ_ROOTED_CLAIM);
        let mut answer = self.inner.answer(request).await?;
        if echoes {
            answer.evidence.push(PQ_ROOTED_CLAIM.into());
        }
        Ok(answer)
    }
}

/// What one call of a service did.
struct Ran {
    result: Result<AiSessionResult, AiSessionCommandError>,
    calls: usize,
    events_before: usize,
    fired: usize,
    /// What the provider was sent.
    prompt: String,
}

fn outputs_of(view: &AiSessionView, service: OtherService) -> &[SessionTurn] {
    match service {
        OtherService::ClaimDraft => &view.claim_drafts,
        OtherService::BreadthDepth => &view.breadth_depth_checks,
        OtherService::Wording => &view.wording_clarifications,
        OtherService::Automatic => &view.automatic_question_outputs,
    }
}

/// The owner's session and the originals of one service's fixture: `visible`
/// (registered by another member for the topic's members), `hidden` (the same
/// member's, readable by nobody else) and `unrelated` (visible, and in no
/// prompt of a claim draft, wording clarification or automatic question).
/// For a wording clarification and an automatic question a claim of the owner
/// cites `visible` and a claim of the other member cites `hidden`; the
/// wording fixture links both claims to the decision as premises. The revised
/// variant (`build(.., true)`) has, for every service but a claim draft, a
/// claim of the owner that cites `visible` version 1 and `visible` revised by
/// the other member after that claim. For a breadth and depth check and an
/// automatic question it also has a claim of the other member that cites
/// `unrelated` (never revised) and a dispute of the owner's claim over
/// `visible` against it.
struct OtherWorld {
    w: Arc<World>,
    service: OtherService,
    session_id: Uuid,
    visible: Uuid,
    hidden: Uuid,
    unrelated: Uuid,
}

impl OtherWorld {
    /// `revise_cited` revises `visible` after the claim of the owner that
    /// cites it (for a wording clarification, after the decision linked it
    /// too); a breadth and depth check has such a claim only in this variant.
    async fn build(service: OtherService, revise_cited: bool) -> Self {
        let w = Arc::new(World::new().await);
        let visible = w.register(MEMBER, "Topic members", VISIBLE_TEXT).await;
        let hidden = w.register(MEMBER, "Only me", HIDDEN_TEXT).await;
        let unrelated = w.register(MEMBER, "Topic members", UNRELATED_TEXT).await;
        w.approve().await;
        let cited_by_breadth_depth = service == OtherService::BreadthDepth && revise_cited;
        if matches!(service, OtherService::Wording | OtherService::Automatic)
            || cited_by_breadth_depth
        {
            let from_visible =
                Self::cite(&w, OWNER, "Claim over the visible original", visible).await;
            if service != OtherService::BreadthDepth {
                let from_hidden =
                    Self::cite(&w, MEMBER, "Claim over the hidden original", hidden).await;
                if service == OtherService::Wording {
                    Self::decide(&w, vec![from_visible, from_hidden]).await;
                }
            }
            if revise_cited {
                if service != OtherService::Wording {
                    let from_unrelated =
                        Self::cite(&w, MEMBER, "Claim over the unrelated original", unrelated)
                            .await;
                    w.command(
                        OWNER,
                        WorkbenchActionWire::RelateClaim {
                            claim_id: from_visible,
                            related_claim_id: from_unrelated,
                            kind: "Disputes".into(),
                        },
                    )
                    .await;
                }
                w.revise(MEMBER, visible, 1, REVISED_TEXT).await;
            }
        }
        let session_id = open_ai_session(
            w.store.as_ref(),
            w.store.as_ref(),
            &w.ids,
            &w.clock,
            &person(OWNER),
            w.topic,
            Some(5),
        )
        .await
        .expect("the owner's session")
        .session_id;
        Self {
            w,
            service,
            session_id,
            visible,
            hidden,
            unrelated,
        }
    }

    /// A claim of `who` that cites version 1 of `material`.
    async fn cite(w: &World, who: u128, body: &str, material: Uuid) -> Uuid {
        w.command(
            who,
            WorkbenchActionWire::RecordClaim {
                body: body.into(),
                form: "Claim".into(),
                state: "Conditional assumption".into(),
                evidence: vec![MaterialCitationWire {
                    material_id: material,
                    version: 1,
                }],
                condition: Some("Only while the pilot runs".into()),
                scope: None,
                review_result: None,
                interprets: Vec::new(),
            },
        )
        .await
    }

    /// The owner, related to the topic, proposes the decision on `premises`.
    async fn decide(w: &World, premises: Vec<Uuid>) {
        handle_membership(
            w.store.as_ref(),
            w.store.clone(),
            &w.ids,
            &w.clock,
            &person(OWNER),
            MembershipRequest {
                command_id: w.ids.next_uuid(),
                topic_id: w.topic,
                member_id: id(OWNER),
                action: MembershipAction::Relate {
                    reason: "Leads the pilot decision".into(),
                },
            },
        )
        .await
        .unwrap();
        let topic_version = w.snapshot().await.access.facts.version;
        handle_agreement(
            w.store.as_ref(),
            w.store.clone(),
            w.store.clone(),
            &w.ids,
            &w.clock,
            &person(OWNER),
            AgreementCommandWire {
                command_id: w.ids.next_uuid(),
                topic_id: w.topic,
                action: AgreementActionWire::ProposeDecision {
                    topic_version,
                    wording: "Adopt a written-decision pilot".into(),
                    conditions: "Only reversible operations".into(),
                    uncertainty: "Pilot duration under review".into(),
                    premises,
                },
            },
        )
        .await
        .unwrap();
    }

    /// How many of the requests of [`OtherWorld::not_fenced`] the service has.
    fn control_count(service: OtherService) -> usize {
        if lists_every_readable_original(service) {
            2
        } else {
            3
        }
    }

    /// What lands in the control runs and must not fail a call, each named
    /// for the failure message. A breadth and depth check lists every
    /// readable original, so only the hidden one is outside its prompt.
    fn not_fenced(&self) -> Vec<(&'static str, WorkbenchActionWire)> {
        let mut controls = Vec::new();
        if !lists_every_readable_original(self.service) {
            controls.push((
                "a readable original no prompt of the service is made from is requested",
                delete(self.unrelated),
            ));
        }
        controls.push((
            "an original the owner cannot read is requested",
            delete(self.hidden),
        ));
        controls.push((
            "an original the owner cannot read is only revised",
            revision(self.hidden),
        ));
        controls
    }

    /// Calls the service on `visible` once, with `plan` landing in its window.
    async fn call(&self, plan: Option<(Window, WorkbenchActionWire)>) -> Ran {
        self.call_on(self.visible, plan).await
    }

    /// [`OtherWorld::call`] with `selected` as the original a claim draft is
    /// asked to be made from.
    async fn call_on(&self, selected: Uuid, plan: Option<(Window, WorkbenchActionWire)>) -> Ran {
        self.call_with(selected, plan, None).await
    }

    /// [`OtherWorld::call_on`] that also stops `stop_share` right after the
    /// admission.
    async fn call_with(
        &self,
        selected: Uuid,
        plan: Option<(Window, WorkbenchActionWire)>,
        stop_share: Option<Uuid>,
    ) -> Ran {
        let landing = Arc::new(Landing {
            world: self.w.clone(),
            plan,
            fired: AtomicUsize::new(0),
            reads: AtomicUsize::new(0),
            skip: 0,
        });
        let model = AnyModel::new();
        let hook = AfterAdmission::new(&self.w, &landing, stop_share);
        let model_ports = AiSessionModelPorts {
            commit: &hook,
            workbench: &*landing,
            ..ports(&self.w, &model)
        };
        let owner = person(OWNER);
        let events_before = self.w.store.event_count();
        let result = match self.service {
            OtherService::ClaimDraft => {
                suggest_claim_draft_with_progress(
                    &model_ports,
                    &owner,
                    SuggestClaimDraftRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id: self.session_id,
                        command_id: id(0x7e01),
                        materials: vec![MaterialCitationWire {
                            material_id: selected,
                            version: 1,
                        }],
                        model_id: "gpt-6-luna",
                        input_budget: Some(12_000),
                    },
                    &*landing,
                )
                .await
            }
            OtherService::BreadthDepth => {
                check_breadth_depth_with_progress(
                    &model_ports,
                    &owner,
                    CheckBreadthDepthRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id: self.session_id,
                        command_id: id(0x7e02),
                        areas: vec![CheckArea {
                            label: "Scope of the pilot".into(),
                            importance: AreaImportance::Normal,
                        }],
                        model_id: "gpt-6-luna",
                        input_budget: Some(12_000),
                    },
                    &*landing,
                )
                .await
            }
            OtherService::Wording => {
                let topic_version = self.w.snapshot().await.access.facts.version;
                let decision = ideapot_application::agreement::decision_stream_id(self.w.topic);
                let wording_version = self
                    .w
                    .store
                    .events()
                    .iter()
                    .filter(|recorded| recorded.header.stream_id == decision)
                    .count() as u64;
                suggest_wording_clarification_with_progress(
                    &model_ports,
                    &owner,
                    SuggestWordingClarificationRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id: self.session_id,
                        command_id: id(0x7e03),
                        topic_version,
                        wording_version,
                        model_id: "gpt-6-luna",
                        input_budget: Some(12_000),
                    },
                    &*landing,
                )
                .await
            }
            OtherService::Automatic => {
                start_automatic_questions_with_progress(
                    &AutomaticQuestionPorts {
                        model: model_ports,
                        ledger: self.w.store.as_ref(),
                    },
                    &owner,
                    StartAutomaticQuestionsRequest {
                        answer_language: ideapot_application::AnswerLanguage::English,
                        session_id: self.session_id,
                        command_id: id(0x7e04),
                        model_id: "gpt-6-luna",
                        input_budget: Some(12_000),
                    },
                    &*landing,
                )
                .await
            }
        };
        Ran {
            result,
            calls: model.calls(),
            events_before,
            fired: landing.fired.load(Ordering::SeqCst),
            prompt: model.prompt(),
        }
    }

    /// The owner's answer to the last question of the started automatic run,
    /// as a command of its own, with `plan` landing in the window of its first
    /// provider step (the answer review).
    async fn answer_first_step(&self, plan: Option<(Window, WorkbenchActionWire)>) -> Ran {
        let (run_id, question_id) = {
            let view = self.w.view(self.session_id).await;
            let run = view.automatic_runs.last().expect("the started run");
            (
                run.state.run_id,
                run.state
                    .questions
                    .last()
                    .expect("the proposed question")
                    .question_id,
            )
        };
        let landing = Arc::new(Landing {
            world: self.w.clone(),
            plan,
            fired: AtomicUsize::new(0),
            reads: AtomicUsize::new(0),
            skip: 1,
        });
        let model = AnyModel::new();
        let model_ports = AiSessionModelPorts {
            workbench: &*landing,
            ..ports(&self.w, &model)
        };
        let events_before = self.w.store.event_count();
        let result = answer_automatic_question_with_progress(
            &AutomaticQuestionPorts {
                model: model_ports,
                ledger: self.w.store.as_ref(),
            },
            &person(OWNER),
            AnswerAutomaticQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: self.session_id,
                run_id,
                question_id,
                command_id: id(0x7e06),
                answer: "The owner's answer to the first question".into(),
                model_id: "gpt-6-luna",
                input_budget: Some(12_000),
            },
            &*landing,
        )
        .await;
        Ran {
            result,
            calls: model.calls(),
            events_before,
            fired: landing.fired.load(Ordering::SeqCst),
            prompt: model.prompt(),
        }
    }

    /// The `ClaimRelated` events of the recorded disputes.
    fn dispute_events(&self) -> Vec<Uuid> {
        self.w
            .store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(
                    &recorded.event,
                    DomainEvent::ClaimRelated(relation) if relation.kind == RelationKind::Disputes
                )
            })
            .map(|recorded| recorded.header.event_id)
            .collect()
    }

    async fn debited(&self) -> u32 {
        self.w.view(self.session_id).await.state.questions_used
    }

    /// A call refused before admission recorded nothing of its own: whatever
    /// the ledger gained since `events_before` is a deletion request.
    fn assert_only_requests_since(&self, events_before: usize, what: &str) {
        let events = self.w.store.events();
        assert!(
            events[events_before..].iter().all(|recorded| matches!(
                recorded.event,
                DomainEvent::MaterialDeletionRequested(_)
            )),
            "{what}: the call recorded an event of its own"
        );
    }

    /// The request that landed in `window` stopped the call: before the
    /// provider, uncharged, for the first two windows; after admission, the
    /// charged conflict with no stored output, for the last.
    async fn assert_refused(&self, ran: &Ran, window: Window, what: &str) {
        assert_eq!(ran.fired, 1, "{what}: the request landed");
        let (expected, calls, debits) = match window {
            Window::BeforeCommit => (AiSessionCommandError::CallConflict, 1, 1),
            Window::AfterAdmission => (AiSessionCommandError::CallConflict, 0, 1),
            Window::ModelWait | Window::BeforeAdmission => (AiSessionCommandError::Conflict, 0, 0),
        };
        assert_eq!(ran.result, Err(expected), "{what}: the refusal");
        assert_eq!(
            ran.calls, calls,
            "{what}: how often the provider was entered"
        );
        assert_eq!(self.debited().await, debits, "{what}: the debit");
        if matches!(window, Window::ModelWait | Window::BeforeAdmission) {
            self.assert_only_requests_since(ran.events_before, what);
        }
        let view = self.w.view(self.session_id).await;
        assert!(
            outputs_of(&view, self.service).is_empty(),
            "{what}: an output was recorded"
        );
        assert!(
            self.w.store.holders_of(FRESH_ANSWER).is_empty(),
            "{what}: the model's text is stored somewhere"
        );
    }

    /// The call went through: one provider call, one recorded output that
    /// carries provenance, and no output left among the turns without one.
    async fn assert_answered(&self, ran: &Ran, what: &str) {
        if let Err(error) = &ran.result {
            panic!("{what}: the call failed with {error:?}");
        }
        assert_eq!(ran.calls, 1, "{what}: how often the provider was entered");
        let view = self.w.view(self.session_id).await;
        let outputs = outputs_of(&view, self.service);
        assert_eq!(outputs.len(), 1, "{what}: the output was recorded");
        assert!(
            outputs[0].provenance.is_some(),
            "{what}: the recorded output has no provenance"
        );
        assert!(
            view.turns.is_empty(),
            "{what}: an output without provenance was left among the turns"
        );
        assert!(
            !self.w.store.holders_of(FRESH_ANSWER).is_empty(),
            "{what}: the derived text is not stored"
        );
    }

    /// The other member asks for the deletion of `material` before the
    /// service is called.
    async fn request_up_front(&self, material: Uuid) {
        self.w
            .send(MEMBER, 0x7c03, delete(material))
            .await
            .expect("the request commits before the call");
    }

    /// A call whose input rests on an original already requested is refused
    /// before the provider: the plain conflict, no call, no debit, and nothing
    /// recorded after the request (`ran.events_before` follows it).
    async fn assert_refused_up_front(&self, ran: &Ran, what: &str) {
        assert_eq!(
            ran.result,
            Err(AiSessionCommandError::Conflict),
            "{what}: the refusal"
        );
        assert_eq!(ran.calls, 0, "{what}: how often the provider was entered");
        assert_eq!(self.debited().await, 0, "{what}: the debit");
        assert_eq!(
            self.w.store.event_count(),
            ran.events_before,
            "{what}: the call recorded an event of its own"
        );
        let view = self.w.view(self.session_id).await;
        assert!(
            outputs_of(&view, self.service).is_empty(),
            "{what}: an output was recorded"
        );
        assert!(
            self.w.store.holders_of(FRESH_ANSWER).is_empty(),
            "{what}: the model's text is stored somewhere"
        );
    }

    /// Which originals the service's prompt is made of.
    fn assert_carried(&self, ran: &Ran, what: &str) {
        let (visible, unrelated) = match self.service {
            OtherService::ClaimDraft => (true, false),
            OtherService::BreadthDepth | OtherService::Automatic => (true, true),
            OtherService::Wording => (false, false),
        };
        assert_eq!(
            ran.prompt.contains(VISIBLE_TEXT),
            visible,
            "{what}: the visible original's text in the prompt"
        );
        assert_eq!(
            ran.prompt.contains(UNRELATED_TEXT),
            unrelated,
            "{what}: the unrelated original's text in the prompt"
        );
        assert!(
            !ran.prompt.contains(HIDDEN_TEXT),
            "{what}: the text of an original the owner cannot read reached the prompt"
        );
    }
}

/// Whether the service's prompt is made of every readable original of the
/// topic (a breadth and depth check lists them; an automatic question offers
/// them as existing evidence), so a request for any of them fences its call.
fn lists_every_readable_original(service: OtherService) -> bool {
    matches!(
        service,
        OtherService::BreadthDepth | OtherService::Automatic
    )
}

/// Every window with each request that must not fail a call of `service`.
async fn assert_nothing_fenced(service: OtherService) {
    assert_nothing_fenced_in(service, &WINDOWS).await;
}

async fn assert_nothing_fenced_in(service: OtherService, windows: &[Window]) {
    for &window in windows {
        for index in 0..OtherWorld::control_count(service) {
            let f = OtherWorld::build(service, false).await;
            let (named, action) = f.not_fenced().remove(index);
            let what = format!("{service:?}, {window:?}, {named}");
            let ran = f.call(Some((window, action))).await;
            assert_eq!(ran.fired, 1, "{what}: the request landed");
            f.assert_answered(&ran, &what).await;
            f.assert_carried(&ran, &what);
        }
    }
}

/// A request for the revised cited original, landing in each window, stops
/// the call exactly as a request for a pinned original does. The prompt of a
/// wording clarification or an automatic question carries no text of it (a
/// breadth and depth check lists its title).
async fn assert_revised_cited_refused_in_every_window(service: OtherService) {
    for window in WINDOWS {
        let f = OtherWorld::build(service, true).await;
        let ran = f.call(Some((window, delete(f.visible)))).await;
        let what = format!("{service:?}, {window:?}, the revised cited original is requested");
        f.assert_refused(&ran, window, &what).await;
        // An automatic question offers every readable original as existing
        // evidence, so a request that lands after the prompt was built finds
        // its text sent; a request that lands before any send finds none.
        if !lists_every_readable_original(service)
            || (service == OtherService::Automatic && window != Window::BeforeCommit)
        {
            assert!(
                !ran.prompt.contains(VISIBLE_TEXT) && !ran.prompt.contains(REVISED_TEXT),
                "{what}: text of the original reached the prompt"
            );
        }
    }
}

/// The revised cited original is requested before the call: refused before
/// the provider.
async fn assert_revised_cited_requested_up_front_refused(service: OtherService) {
    let f = OtherWorld::build(service, true).await;
    f.request_up_front(f.visible).await;
    let ran = f.call(None).await;
    let what = format!("{service:?}, requested before the call, the revised cited original");
    assert_eq!(ran.fired, 0, "{what}: nothing landed during the call");
    f.assert_refused_up_front(&ran, &what).await;
}

/// The revised cited original is requested before the call, for a service whose
/// prompt carries every claim record of the topic: the claim that cites it is
/// left out like a connector-derived record, and so is the dispute of that
/// claim against a claim over an unrevised original, so the call is answered,
/// and neither its prompt nor its recorded provenance rests on the original.
async fn assert_revised_cited_requested_up_front_answered_without_record(service: OtherService) {
    let f = OtherWorld::build(service, true).await;
    f.request_up_front(f.visible).await;
    let ran = f.call(None).await;
    let what = format!("{service:?}, requested before the call, the revised cited original");
    assert_eq!(ran.fired, 0, "{what}: nothing landed during the call");
    f.assert_answered(&ran, &what).await;
    assert!(
        !ran.prompt.contains("Claim over the visible original"),
        "{what}: the claim over the requested original is in the prompt"
    );
    assert!(
        !ran.prompt.contains(VISIBLE_TEXT) && !ran.prompt.contains(REVISED_TEXT),
        "{what}: text or title of the requested original is in the prompt"
    );
    assert!(
        !ran.prompt.contains(HIDDEN_TEXT),
        "{what}: the text of an original the owner cannot read reached the prompt"
    );
    let view = f.w.view(f.session_id).await;
    let output = &outputs_of(&view, service)[0];
    let revisions: Vec<Uuid> =
        f.w.store
            .events()
            .iter()
            .filter(|recorded| {
                recorded.header.stream_id == f.visible
                    && matches!(recorded.event, DomainEvent::MaterialRevised(_))
            })
            .map(|recorded| recorded.header.event_id)
            .collect();
    assert!(!revisions.is_empty(), "{what}: the fixture revised it");
    let provenance = output
        .provenance
        .as_ref()
        .expect("the recorded output has provenance");
    assert!(
        provenance
            .used_event_ids
            .iter()
            .all(|event| !revisions.contains(event)),
        "{what}: the output records the revision event of the requested original"
    );
    let disputes = f.dispute_events();
    assert!(
        !disputes.is_empty(),
        "{what}: the fixture recorded a dispute"
    );
    assert!(
        provenance
            .used_event_ids
            .iter()
            .all(|event| !disputes.contains(event)),
        "{what}: the output records the dispute of a claim over the requested original"
    );
    let snapshot = f.w.snapshot().await;
    // A breadth and depth check lists every other readable original's title,
    // so only the requested original must be no root of the output.
    assert!(
        !AiImpact::provenance_roots(id(OWNER), &snapshot, &view, &[output.answer_ref.content_id])
            .contains(&f.visible),
        "{what}: the output has a root in the requested original"
    );

    // Control: with no request the same fixture records the dispute, so the
    // absence above is the request's doing.
    let control = OtherWorld::build(service, true).await;
    let ran = control.call(None).await;
    let what = format!("{service:?}, no request, the revised cited original");
    control.assert_answered(&ran, &what).await;
    let view = control.w.view(control.session_id).await;
    let used = &outputs_of(&view, service)[0]
        .provenance
        .as_ref()
        .expect("the recorded output has provenance")
        .used_event_ids;
    let disputes = control.dispute_events();
    assert!(
        !disputes.is_empty(),
        "{what}: the fixture recorded a dispute"
    );
    assert!(
        disputes.iter().all(|event| used.contains(event)),
        "{what}: the output does not record the dispute"
    );
}

/// The answer command of an automatic run whose first provider step (the
/// answer review) rests on the revised cited original: a request for it that
/// lands in `window` stops the step, through the roots of the earlier question
/// output it carries. Before admission: the plain conflict, no provider call,
/// no debit; after it: the charged conflict. Nothing of the step is recorded.
async fn assert_automatic_answer_step_refused(window: Window) {
    let f = OtherWorld::build(OtherService::Automatic, true).await;
    let what =
        format!("automatic answer step, {window:?}, the revised cited original is requested");
    let started = f.call(None).await;
    f.assert_answered(&started, &what).await;
    let debited_by_start = f.debited().await;
    let ran = f.answer_first_step(Some((window, delete(f.visible)))).await;
    assert_eq!(ran.fired, 1, "{what}: the request landed");
    let (expected, calls, debit) = if window == Window::BeforeCommit {
        (AiSessionCommandError::CallConflict, 1, debited_by_start + 1)
    } else {
        (AiSessionCommandError::Conflict, 0, debited_by_start)
    };
    assert_eq!(ran.result, Err(expected), "{what}: the refusal");
    assert_eq!(
        ran.calls, calls,
        "{what}: how often the provider was entered"
    );
    assert_eq!(f.debited().await, debit, "{what}: the debit");
    let view = f.w.view(f.session_id).await;
    assert!(
        view.automatic_step_outputs.is_empty(),
        "{what}: the answer review was recorded"
    );
    assert_eq!(
        view.automatic_question_outputs.len(),
        1,
        "{what}: a next question was recorded"
    );
    assert!(
        f.w.store
            .holders_of(&format!("{FRESH_ANSWER}: settled"))
            .is_empty(),
        "{what}: the text of the review is stored somewhere"
    );
}

/// Control: the same fixture without the revision, the original requested
/// before the call, is answered; a service that lists every readable original
/// no longer lists it.
async fn assert_unrevised_requested_up_front_answered(service: OtherService) {
    let f = OtherWorld::build(service, false).await;
    f.request_up_front(f.visible).await;
    let ran = f.call(None).await;
    let what = format!("{service:?}, requested before the call, the unrevised original");
    assert_eq!(ran.fired, 0, "{what}: nothing landed during the call");
    f.assert_answered(&ran, &what).await;
    if lists_every_readable_original(service) {
        assert!(
            !ran.prompt.contains(VISIBLE_TEXT),
            "{what}: the requested original is listed in the prompt"
        );
        assert!(
            !ran.prompt.contains(HIDDEN_TEXT),
            "{what}: the text of an original the owner cannot read reached the prompt"
        );
    } else {
        f.assert_carried(&ran, &what);
    }
}

#[tokio::test]
async fn model_input_root_a_selected_original_stops_a_claim_draft_in_every_window() {
    // Already blocked: the selected original is pinned by stream version.
    for window in WINDOWS {
        let f = OtherWorld::build(OtherService::ClaimDraft, false).await;
        let ran = f.call(Some((window, delete(f.visible)))).await;
        f.assert_refused(&ran, window, &format!("claim draft, {window:?}"))
            .await;
    }
}

#[tokio::test]
async fn model_input_root_an_unselected_or_unreadable_original_fails_no_claim_draft() {
    assert_nothing_fenced(OtherService::ClaimDraft).await;
}

#[tokio::test]
async fn model_input_root_an_unreadable_original_cannot_be_selected_for_a_claim_draft() {
    // Refuted by input construction: an original the owner cannot read is not
    // a source the draft can be made from, whether or not it was requested.
    let f = OtherWorld::build(OtherService::ClaimDraft, false).await;
    f.w.send(MEMBER, 0x7c02, delete(f.hidden)).await.unwrap();
    let ran = f.call_on(f.hidden, None).await;
    assert_eq!(
        ran.result,
        Err(AiSessionCommandError::NotFound),
        "the same refusal as for a material that does not exist"
    );
    assert_eq!(ran.calls, 0, "the provider was never entered");
    assert_eq!(f.debited().await, 0, "nothing was charged");
    assert_eq!(
        f.w.store.event_count(),
        ran.events_before,
        "the refused call recorded nothing"
    );
}

#[tokio::test]
async fn model_input_root_a_listed_original_stops_a_breadth_depth_check_in_every_window() {
    // Already blocked: every readable original's title is in the prompt and
    // pinned by stream version.
    for window in WINDOWS {
        let f = OtherWorld::build(OtherService::BreadthDepth, false).await;
        let ran = f.call(Some((window, delete(f.visible)))).await;
        f.assert_refused(&ran, window, &format!("breadth and depth, {window:?}"))
            .await;
    }
}

#[tokio::test]
async fn model_input_root_an_unreadable_original_is_never_listed_and_fails_no_breadth_depth_check()
{
    // Refuted by input construction: the check lists only the titles of the
    // originals the owner may read, so a request for another one changes
    // nothing it sent; `assert_carried` shows its text is not in the prompt.
    assert_nothing_fenced(OtherService::BreadthDepth).await;
}

#[tokio::test]
async fn model_input_root_a_cited_original_is_no_text_of_a_wording_prompt_and_fails_no_window() {
    // Refuted by input construction: the premises are claim records, so the
    // text of the originals they cite is not sent. Includes a premise whose
    // cited original the owner cannot read.
    for window in WINDOWS {
        let f = OtherWorld::build(OtherService::Wording, false).await;
        let ran = f.call(Some((window, delete(f.visible)))).await;
        let what = format!("wording, {window:?}, the cited original is requested");
        assert_eq!(ran.fired, 1, "{what}: the request landed");
        f.assert_answered(&ran, &what).await;
        f.assert_carried(&ran, &what);
    }
    assert_nothing_fenced(OtherService::Wording).await;
}

#[tokio::test]
async fn model_input_root_wording_a_revised_cited_original_requested_in_every_window_is_refused() {
    // The prompt carries no text of the original, but the output would record
    // the revision event of the cited original's stream, which makes the
    // original a root of the output.
    assert_revised_cited_refused_in_every_window(OtherService::Wording).await;
}

#[tokio::test]
async fn model_input_root_breadth_depth_a_revised_cited_original_requested_in_every_window_is_refused(
) {
    // Already blocked: the listed title is pinned by stream version.
    assert_revised_cited_refused_in_every_window(OtherService::BreadthDepth).await;
}

#[tokio::test]
async fn model_input_root_automatic_a_revised_cited_original_requested_in_every_window_is_refused()
{
    // Already blocked: the claim-cited readable original is pinned by stream
    // version.
    assert_revised_cited_refused_in_every_window(OtherService::Automatic).await;
}

#[tokio::test]
async fn model_input_root_wording_a_revised_cited_original_requested_before_the_call_is_refused() {
    assert_revised_cited_requested_up_front_refused(OtherService::Wording).await;
}

#[tokio::test]
async fn model_input_root_breadth_depth_a_revised_cited_original_requested_before_the_call_is_answered_without_the_requested_originals_record(
) {
    assert_revised_cited_requested_up_front_answered_without_record(OtherService::BreadthDepth)
        .await;
}

#[tokio::test]
async fn model_input_root_automatic_a_revised_cited_original_requested_before_the_call_is_answered_without_the_requested_originals_record(
) {
    assert_revised_cited_requested_up_front_answered_without_record(OtherService::Automatic).await;
}

#[tokio::test]
async fn model_input_root_wording_an_unrevised_cited_original_requested_before_the_call_is_answered(
) {
    assert_unrevised_requested_up_front_answered(OtherService::Wording).await;
}

#[tokio::test]
async fn model_input_root_breadth_depth_an_unrevised_original_requested_before_the_call_is_not_listed(
) {
    assert_unrevised_requested_up_front_answered(OtherService::BreadthDepth).await;
}

#[tokio::test]
async fn model_input_root_automatic_an_unrevised_cited_original_requested_before_the_call_is_answered(
) {
    assert_unrevised_requested_up_front_answered(OtherService::Automatic).await;
}

#[tokio::test]
async fn model_input_root_claim_draft_selecting_an_original_requested_before_the_call_is_refused() {
    // Passing evidence: the owner selects `visible` after its request is
    // already recorded.
    let f = OtherWorld::build(OtherService::ClaimDraft, false).await;
    f.request_up_front(f.visible).await;
    let ran = f.call(None).await;
    let what = "claim draft, requested before the call, the selected original";
    assert_eq!(
        ran.result,
        Err(AiSessionCommandError::Denied),
        "{what}: a requested original is no usable source, the same refusal as an excluded one"
    );
    assert_eq!(ran.calls, 0, "{what}: how often the provider was entered");
    assert_eq!(f.debited().await, 0, "{what}: the debit");
    assert_eq!(
        f.w.store.event_count(),
        ran.events_before,
        "{what}: the call recorded an event of its own"
    );
    let view = f.w.view(f.session_id).await;
    assert!(
        outputs_of(&view, OtherService::ClaimDraft).is_empty(),
        "{what}: an output was recorded"
    );
    assert!(
        f.w.store.holders_of(FRESH_ANSWER).is_empty(),
        "{what}: the model's text is stored somewhere"
    );
}

#[tokio::test]
async fn model_input_root_a_claim_cited_original_stops_an_automatic_question_in_every_window() {
    // Already blocked: a readable original that a claim in the prompt cites is
    // pinned by stream version.
    for window in WINDOWS {
        let f = OtherWorld::build(OtherService::Automatic, false).await;
        let ran = f.call(Some((window, delete(f.visible)))).await;
        f.assert_refused(&ran, window, &format!("automatic question, {window:?}"))
            .await;
    }
}

#[tokio::test]
async fn model_input_root_an_unreadable_cited_original_is_no_text_of_an_automatic_prompt() {
    // Refuted by input construction: the prompt carries the claim records,
    // never the text of an original they cite, and an original the owner
    // cannot read is no stream the call pins.
    assert_nothing_fenced(OtherService::Automatic).await;
}

#[tokio::test]
async fn model_input_root_every_operating_path_records_provenance() {
    // `untraced`: an output with no recorded provenance would stay among the
    // session's turns; the four services leave none there.
    for service in [
        OtherService::ClaimDraft,
        OtherService::BreadthDepth,
        OtherService::Wording,
        OtherService::Automatic,
    ] {
        let f = OtherWorld::build(service, false).await;
        let ran = f.call(None).await;
        f.assert_answered(&ran, &format!("{service:?}, no request"))
            .await;
        assert_eq!(ran.fired, 0, "{service:?}: nothing landed");
    }
}

#[tokio::test]
async fn model_input_root_the_automatic_answer_path_records_provenance_for_every_step() {
    let f = OtherWorld::build(OtherService::Automatic, false).await;
    let started = f.call(None).await;
    f.assert_answered(&started, "automatic start").await;
    let (run_id, question_id) = {
        let view = f.w.view(f.session_id).await;
        let run = view.automatic_runs.last().expect("the started run");
        (
            run.state.run_id,
            run.state
                .questions
                .last()
                .expect("the proposed question")
                .question_id,
        )
    };
    let model = AnyModel::new();
    answer_automatic_question_with_progress(
        &AutomaticQuestionPorts {
            model: ports(&f.w, &model),
            ledger: f.w.store.as_ref(),
        },
        &person(OWNER),
        AnswerAutomaticQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: f.session_id,
            run_id,
            question_id,
            command_id: id(0x7e05),
            answer: "The owner's answer to the first question".into(),
            model_id: "gpt-6-luna",
            input_budget: Some(12_000),
        },
        &NoProgress,
    )
    .await
    .expect("the answer continues the run");
    let view = f.w.view(f.session_id).await;
    assert_eq!(
        view.automatic_step_outputs.len(),
        1,
        "the answer review was recorded"
    );
    assert_eq!(
        view.automatic_question_outputs.len(),
        2,
        "the next question was recorded"
    );
    for turn in view
        .automatic_step_outputs
        .iter()
        .chain(&view.automatic_question_outputs)
    {
        assert!(
            turn.provenance.is_some(),
            "an automatic output has no provenance"
        );
    }
    assert!(
        view.turns.is_empty(),
        "an output without provenance was left among the turns"
    );
}

#[tokio::test]
async fn model_input_root_automatic_answer_step_without_a_request_is_answered() {
    // Control of the three tests below: the same fixture and command with
    // nothing landing records the review and the next question.
    let f = OtherWorld::build(OtherService::Automatic, true).await;
    let started = f.call(None).await;
    f.assert_answered(&started, "automatic start").await;
    let ran = f.answer_first_step(None).await;
    assert_eq!(ran.fired, 0, "nothing landed");
    if let Err(error) = &ran.result {
        panic!("the answer command failed with {error:?}");
    }
    assert_eq!(ran.calls, 2, "the review and the next question were asked");
    let view = f.w.view(f.session_id).await;
    assert_eq!(
        view.automatic_step_outputs.len(),
        1,
        "the answer review was recorded"
    );
    assert_eq!(
        view.automatic_question_outputs.len(),
        2,
        "the next question was recorded"
    );
}

#[tokio::test]
async fn model_input_root_automatic_answer_step_a_request_at_model_wait_is_refused() {
    assert_automatic_answer_step_refused(Window::ModelWait).await;
}

#[tokio::test]
async fn model_input_root_automatic_answer_step_a_request_before_admission_is_refused() {
    assert_automatic_answer_step_refused(Window::BeforeAdmission).await;
}

#[tokio::test]
async fn model_input_root_automatic_answer_step_a_request_before_the_commit_is_refused() {
    assert_automatic_answer_step_refused(Window::BeforeCommit).await;
}

// ── The private question and an already requested lineage (8.38) ─────────
//
// The private question assembles every claim and dispute record of the topic
// the asker may read. A claim cites an original; a later revision or
// withdrawal of that original is a lineage event the claim record puts into
// the prompt's provenance. When the deletion of that original was requested
// before the call, the record must be withheld (the existing withheld marker)
// before any body of it is read.

const PQ_ROOTED_CLAIM: &str = "Claim over the original M";
const PQ_OTHER_CLAIM: &str = "Claim over the other original U";
/// What the prompt tells when a record was withheld, from the assembler.
const PQ_WITHHELD_NOTICE: &str =
    "Some records were withheld because their sources are not sent to the AI";
/// How a standalone claim record of `PQ_OTHER_CLAIM` starts in a prompt; a
/// dispute quotes the body instead.
const PQ_OTHER_CLAIM_STANDALONE: &str = "[조건 · 조건부 가정] Claim over the other original U";
/// What a dispute record of the prompt says between its two claims.
const PQ_DISPUTE_TEXT: &str = "에 반론한다";
/// The reason of the objection the 8.38 objection tests select.
const PQ_OBJECTION_REASON: &str = "The claim over the original M needs correction";
/// The refusal text of a request that would carry material whose source the
/// AI never receives, from the assembler.
const PQ_SOURCE_NOT_SENT: MessageCodeWire = MessageCodeWire::SourceNotSent;

/// What happened to the original M after the claim cited it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PqChange {
    Nothing,
    Revised,
    Withdrawn,
}

/// The one dispute of the fixture, if any, between the claim over M and the
/// claim over the other original U.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PqDispute {
    None,
    /// The claim over M disputes the claim over U.
    RootedAgainstOther,
    /// The claim over U disputes the claim over M.
    OtherAgainstRooted,
}

#[derive(Clone, Copy, Debug)]
struct PqSetup {
    /// Whether the asker (the owner) may read M; if not, M belongs to the
    /// other member alone and so does the claim that cites it.
    readable: bool,
    change: PqChange,
    dispute: PqDispute,
}

/// The owner's session, one claim over the original M, one claim over the
/// other original U (never changed, never requested) and the planned change
/// and dispute.
struct PqWorld {
    w: Arc<World>,
    session_id: Uuid,
    original: Uuid,
    rooted_claim: Uuid,
}

impl PqWorld {
    async fn build(setup: PqSetup) -> Self {
        let w = Arc::new(World::new().await);
        let audience = if setup.readable {
            "Topic members"
        } else {
            "Only me"
        };
        let original = w.register(MEMBER, audience, VISIBLE_TEXT).await;
        let other = w.register(MEMBER, "Topic members", UNRELATED_TEXT).await;
        w.approve().await;
        let author = if setup.readable { OWNER } else { MEMBER };
        let rooted_claim = OtherWorld::cite(&w, author, PQ_ROOTED_CLAIM, original).await;
        let other_claim = OtherWorld::cite(&w, MEMBER, PQ_OTHER_CLAIM, other).await;
        let relation = match setup.dispute {
            PqDispute::None => None,
            PqDispute::RootedAgainstOther => Some((author, rooted_claim, other_claim)),
            PqDispute::OtherAgainstRooted => Some((MEMBER, other_claim, rooted_claim)),
        };
        if let Some((who, from, to)) = relation {
            w.command(
                who,
                WorkbenchActionWire::RelateClaim {
                    claim_id: from,
                    related_claim_id: to,
                    kind: "Disputes".into(),
                },
            )
            .await;
        }
        match setup.change {
            PqChange::Nothing => {}
            PqChange::Revised => w.revise(MEMBER, original, 1, REVISED_TEXT).await,
            PqChange::Withdrawn => {
                w.command(
                    MEMBER,
                    WorkbenchActionWire::WithdrawMaterial {
                        material_id: original,
                        reason: "Withdrawn by its registrant".into(),
                    },
                )
                .await;
            }
        }
        let session_id = open_ai_session(
            w.store.as_ref(),
            w.store.as_ref(),
            &w.ids,
            &w.clock,
            &person(OWNER),
            w.topic,
            Some(5),
        )
        .await
        .expect("the owner's session")
        .session_id;
        Self {
            w,
            session_id,
            original,
            rooted_claim,
        }
    }

    /// The registrant asks for the deletion of M before the question.
    async fn request_up_front(&self) {
        self.w
            .send(MEMBER, 0x7c05, delete(self.original))
            .await
            .expect("the request commits before the question");
    }

    /// The owner, who wrote the claim over M, raises an objection to it.
    async fn raise_objection(&self) -> Uuid {
        self.w
            .command(
                OWNER,
                WorkbenchActionWire::RaiseObjection {
                    claim_id: self.rooted_claim,
                    version: 1,
                    cited_evidence: None,
                    reason: PQ_OBJECTION_REASON.into(),
                },
            )
            .await
    }

    /// The raising event and the stored reason of the objection.
    fn objection_record(&self, objection: Uuid) -> (Uuid, ContentRef) {
        self.w
            .store
            .events()
            .into_iter()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::ObjectionRaised(raised) if raised.objection_id == objection => {
                    Some((recorded.header.event_id, raised.reason.clone()))
                }
                _ => None,
            })
            .expect("the objection was raised")
    }

    /// The owner's private question, through the real service, with a
    /// provider that keeps what it was sent.
    async fn ask(&self) -> Ran {
        self.ask_selecting(None).await
    }

    /// The same question, selecting `objection` when there is one.
    async fn ask_selecting(&self, objection: Option<Uuid>) -> Ran {
        let model = AnyModel::new();
        let events_before = self.w.store.event_count();
        let result = ask_question_with_progress(
            &ports(&self.w, &model),
            &person(OWNER),
            AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: self.session_id,
                command_id: id(0x7f01),
                question: "What do the recorded claims say?".into(),
                objection_id: objection,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12_000),
            },
            &NoProgress,
        )
        .await;
        Ran {
            result,
            calls: model.calls(),
            events_before,
            fired: 0,
            prompt: model.prompt(),
        }
    }

    /// The call was answered and stored: one provider call, a real prompt,
    /// one turn of the session that carries provenance. Returns the turn.
    async fn stored_turn(&self, ran: &Ran, what: &str) -> SessionTurn {
        match &ran.result {
            Ok(result) => assert!(result.answer.is_some(), "{what}: no answer was returned"),
            Err(error) => panic!("{what}: the question failed with {error:?}"),
        }
        assert_eq!(ran.calls, 1, "{what}: how often the provider was entered");
        assert!(
            ran.prompt.contains("What do the recorded claims say?"),
            "{what}: the provider was not sent the question"
        );
        let view = self.w.view(self.session_id).await;
        assert_eq!(view.turns.len(), 1, "{what}: the answer is one stored turn");
        let turn = view.turns.into_iter().next().unwrap();
        assert!(
            turn.provenance.is_some(),
            "{what}: the stored turn has no provenance"
        );
        assert!(
            turn.answer.contains(FRESH_ANSWER),
            "{what}: the stored answer is not readable"
        );
        assert!(
            !self.w.store.holders_of(FRESH_ANSWER).is_empty(),
            "{what}: the answer text is not stored"
        );
        turn
    }

    /// The revision or withdrawal events of M.
    fn change_events(&self) -> Vec<Uuid> {
        self.w
            .stream(self.original)
            .into_iter()
            .filter(|recorded| {
                matches!(
                    recorded.event,
                    DomainEvent::MaterialRevised(_) | DomainEvent::MaterialWithdrawn(_)
                )
            })
            .map(|recorded| recorded.header.event_id)
            .collect()
    }

    /// The recording event and the stored texts of the claim over M.
    fn rooted_claim_record(&self) -> (Uuid, Vec<ContentRef>) {
        self.w
            .store
            .events()
            .into_iter()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::ClaimRecorded(claim) if claim.claim_id == self.rooted_claim => {
                    let mut refs = vec![claim.body.clone()];
                    refs.extend(claim.condition.clone());
                    refs.extend(claim.scope.clone());
                    Some((recorded.header.event_id, refs))
                }
                _ => None,
            })
            .expect("the claim over M was recorded")
    }

    /// The `ClaimRelated` events of the recorded disputes.
    fn pq_dispute_events(&self) -> Vec<Uuid> {
        self.w
            .store
            .events()
            .iter()
            .filter(|recorded| {
                matches!(
                    &recorded.event,
                    DomainEvent::ClaimRelated(relation) if relation.kind == RelationKind::Disputes
                )
            })
            .map(|recorded| recorded.header.event_id)
            .collect()
    }

    /// The roots the stored turn rests on, as the owner's impact names them.
    async fn roots_of(&self, turn: &SessionTurn) -> BTreeSet<Uuid> {
        let snapshot = self.w.snapshot().await;
        let view = self.w.view(self.session_id).await;
        AiImpact::provenance_roots(id(OWNER), &snapshot, &view, &[turn.answer_ref.content_id])
    }

    /// The claim over M was withheld before any body of it was read: the
    /// answer is stored and readable, and neither its prompt nor its stored
    /// answer nor its provenance rests on M.
    async fn assert_rooted_claim_withheld(&self, ran: &Ran, what: &str) -> SessionTurn {
        let turn = self.stored_turn(ran, what).await;
        let provenance = turn.provenance.as_ref().unwrap();
        assert!(
            !ran.prompt.contains(PQ_ROOTED_CLAIM),
            "{what}: the claim over the requested original is in the prompt"
        );
        assert!(
            !ran.prompt.contains(VISIBLE_TEXT) && !ran.prompt.contains(REVISED_TEXT),
            "{what}: text of the requested original is in the prompt"
        );
        assert!(
            ran.prompt.contains(PQ_WITHHELD_NOTICE),
            "{what}: the prompt does not tell that a record was withheld"
        );
        assert!(
            !turn.answer.contains(PQ_ROOTED_CLAIM) && !turn.answer.contains(REVISED_TEXT),
            "{what}: the stored answer carries the claim over the requested original"
        );
        let changes = self.change_events();
        assert!(!changes.is_empty(), "{what}: the fixture changed M");
        assert!(
            provenance
                .used_event_ids
                .iter()
                .all(|event| !changes.contains(event)),
            "{what}: the provenance records the change event of the requested original"
        );
        let (claim_event, claim_refs) = self.rooted_claim_record();
        assert!(
            !provenance.used_event_ids.contains(&claim_event),
            "{what}: the provenance records the claim over the requested original"
        );
        assert!(
            provenance
                .used_content
                .iter()
                .all(|content| !claim_refs.contains(content)),
            "{what}: the provenance references a body of the claim over the requested original"
        );
        assert!(
            !self.roots_of(&turn).await.contains(&self.original),
            "{what}: the stored answer has a root in the requested original"
        );
        assert!(
            !self
                .w
                .impact(OWNER, self.session_id)
                .await
                .withholds(turn.answer_ref.content_id),
            "{what}: the stored answer reads as withheld"
        );
        turn
    }

    /// The claim over U is a record of its own in the prompt, however the
    /// claim over M fared.
    fn assert_other_claim_kept(&self, ran: &Ran, what: &str) {
        assert!(
            ran.prompt.contains(PQ_OTHER_CLAIM_STANDALONE),
            "{what}: the unrelated claim is not a record of the prompt"
        );
    }
}

#[tokio::test]
async fn private_question_requested_lineage_control_without_a_request_keeps_claim_dispute_and_revision_event(
) {
    let f = PqWorld::build(PqSetup {
        readable: true,
        change: PqChange::Revised,
        dispute: PqDispute::RootedAgainstOther,
    })
    .await;
    let ran = f.ask().await;
    let what = "no request, the cited original was revised";
    let turn = f.stored_turn(&ran, what).await;
    let provenance = turn.provenance.as_ref().unwrap();
    assert!(
        ran.prompt.contains(PQ_ROOTED_CLAIM),
        "{what}: the claim is not in the prompt"
    );
    assert!(
        ran.prompt.contains(PQ_DISPUTE_TEXT),
        "{what}: the dispute is not in the prompt"
    );
    f.assert_other_claim_kept(&ran, what);
    assert!(
        !ran.prompt.contains(PQ_WITHHELD_NOTICE),
        "{what}: a record was withheld without a request"
    );
    let changes = f.change_events();
    assert!(!changes.is_empty(), "{what}: the fixture revised M");
    assert!(
        changes
            .iter()
            .all(|event| provenance.used_event_ids.contains(event)),
        "{what}: the provenance does not record the revision event"
    );
    let disputes = f.pq_dispute_events();
    assert!(
        !disputes.is_empty(),
        "{what}: the fixture recorded a dispute"
    );
    assert!(
        disputes
            .iter()
            .all(|event| provenance.used_event_ids.contains(event)),
        "{what}: the provenance does not record the dispute"
    );
    assert!(
        f.roots_of(&turn).await.contains(&f.original),
        "{what}: the answer has no root in the cited original"
    );
}

#[tokio::test]
async fn private_question_requested_lineage_a_revised_cited_original_withholds_the_claim() {
    let f = PqWorld::build(PqSetup {
        readable: true,
        change: PqChange::Revised,
        dispute: PqDispute::None,
    })
    .await;
    f.request_up_front().await;
    let ran = f.ask().await;
    let what = "requested before the question, the cited original was revised";
    f.assert_rooted_claim_withheld(&ran, what).await;
    f.assert_other_claim_kept(&ran, what);
}

#[tokio::test]
async fn private_question_requested_lineage_a_withdrawn_cited_original_withholds_the_claim() {
    let f = PqWorld::build(PqSetup {
        readable: true,
        change: PqChange::Withdrawn,
        dispute: PqDispute::None,
    })
    .await;
    f.request_up_front().await;
    let ran = f.ask().await;
    let what = "requested before the question, the cited original was withdrawn";
    f.assert_rooted_claim_withheld(&ran, what).await;
    f.assert_other_claim_kept(&ran, what);
}

#[tokio::test]
async fn private_question_requested_lineage_a_dispute_whose_first_claim_is_rooted_is_not_sent() {
    let f = PqWorld::build(PqSetup {
        readable: true,
        change: PqChange::Revised,
        dispute: PqDispute::RootedAgainstOther,
    })
    .await;
    f.request_up_front().await;
    let ran = f.ask().await;
    let what = "requested before the question, the rooted claim disputes another";
    let turn = f.assert_rooted_claim_withheld(&ran, what).await;
    assert!(
        !ran.prompt.contains(PQ_DISPUTE_TEXT),
        "{what}: the dispute text is in the prompt"
    );
    let disputes = f.pq_dispute_events();
    assert!(
        !disputes.is_empty(),
        "{what}: the fixture recorded a dispute"
    );
    let provenance = turn.provenance.as_ref().unwrap();
    assert!(
        provenance
            .used_event_ids
            .iter()
            .all(|event| !disputes.contains(event)),
        "{what}: the provenance records the dispute event"
    );
    f.assert_other_claim_kept(&ran, what);
}

#[tokio::test]
async fn private_question_requested_lineage_a_dispute_whose_second_claim_is_rooted_is_not_sent() {
    let f = PqWorld::build(PqSetup {
        readable: true,
        change: PqChange::Revised,
        dispute: PqDispute::OtherAgainstRooted,
    })
    .await;
    f.request_up_front().await;
    let ran = f.ask().await;
    let what = "requested before the question, another claim disputes the rooted one";
    let turn = f.assert_rooted_claim_withheld(&ran, what).await;
    assert!(
        !ran.prompt.contains(PQ_DISPUTE_TEXT),
        "{what}: the dispute text is in the prompt"
    );
    let disputes = f.pq_dispute_events();
    assert!(
        !disputes.is_empty(),
        "{what}: the fixture recorded a dispute"
    );
    let provenance = turn.provenance.as_ref().unwrap();
    assert!(
        provenance
            .used_event_ids
            .iter()
            .all(|event| !disputes.contains(event)),
        "{what}: the provenance records the dispute event"
    );
    f.assert_other_claim_kept(&ran, what);
}

#[tokio::test]
async fn private_question_requested_lineage_an_unrelated_perspective_is_still_sent_and_the_answer_stored(
) {
    let f = PqWorld::build(PqSetup {
        readable: true,
        change: PqChange::Revised,
        dispute: PqDispute::RootedAgainstOther,
    })
    .await;
    f.request_up_front().await;
    let ran = f.ask().await;
    let what = "requested before the question, an unrelated claim";
    let turn = f.stored_turn(&ran, what).await;
    f.assert_other_claim_kept(&ran, what);
    // The claim over U is the only other claim of the fixture.
    let other_body =
        f.w.store
            .events()
            .iter()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::ClaimRecorded(claim) if claim.claim_id != f.rooted_claim => {
                    Some(claim.body.clone())
                }
                _ => None,
            })
            .expect("the claim over U was recorded");
    let provenance = turn.provenance.as_ref().unwrap();
    assert!(
        provenance.used_content.contains(&other_body),
        "{what}: the unrelated claim's body is not recorded as used"
    );
}

#[tokio::test]
async fn private_question_requested_lineage_a_plain_citation_alone_hides_no_claim_and_refuses_no_question(
) {
    let f = PqWorld::build(PqSetup {
        readable: true,
        change: PqChange::Nothing,
        dispute: PqDispute::RootedAgainstOther,
    })
    .await;
    f.request_up_front().await;
    let ran = f.ask().await;
    let what = "requested before the question, the cited original never changed";
    f.stored_turn(&ran, what).await;
    assert!(
        ran.prompt.contains(PQ_ROOTED_CLAIM),
        "{what}: the claim was withheld by a plain citation"
    );
    assert!(
        ran.prompt.contains(PQ_DISPUTE_TEXT),
        "{what}: the dispute was withheld by a plain citation"
    );
    f.assert_other_claim_kept(&ran, what);
    assert!(
        !ran.prompt.contains(PQ_WITHHELD_NOTICE),
        "{what}: a record was withheld"
    );
}

#[tokio::test]
async fn private_question_requested_lineage_an_original_the_asker_cannot_read_is_classified_by_a_real_prompt(
) {
    // The claim cites an original only its registrant reads. The asker sees
    // no change event of it (`visible_evidence_changes` skips an original the
    // asker may not read), so the claim record carries no lineage of it with
    // or without the request; the prompt below is the evidence.
    for requested in [false, true] {
        let f = PqWorld::build(PqSetup {
            readable: false,
            change: PqChange::Revised,
            dispute: PqDispute::None,
        })
        .await;
        if requested {
            f.request_up_front().await;
        }
        let ran = f.ask().await;
        let what = format!("the asker cannot read M, requested: {requested}");
        let turn = f.stored_turn(&ran, &what).await;
        assert!(
            ran.prompt.contains(PQ_ROOTED_CLAIM),
            "{what}: the claim is not in the prompt"
        );
        f.assert_other_claim_kept(&ran, &what);
        assert!(
            !ran.prompt.contains(VISIBLE_TEXT) && !ran.prompt.contains(REVISED_TEXT),
            "{what}: text of the original reached the prompt"
        );
        let changes = f.change_events();
        assert!(!changes.is_empty(), "{what}: the fixture revised M");
        let provenance = turn.provenance.as_ref().unwrap();
        assert!(
            provenance
                .used_event_ids
                .iter()
                .all(|event| !changes.contains(event)),
            "{what}: the provenance records a change event of an original the asker cannot read"
        );
    }
}

#[tokio::test]
async fn private_question_requested_lineage_objection_on_a_rooted_claim_is_refused_before_any_provider_call(
) {
    for change in [PqChange::Revised, PqChange::Withdrawn] {
        let f = PqWorld::build(PqSetup {
            readable: true,
            change,
            dispute: PqDispute::None,
        })
        .await;
        let objection = f.raise_objection().await;
        f.request_up_front().await;
        let ran = f.ask_selecting(Some(objection)).await;
        let what = format!("requested before the question, objection on the claim, {change:?}");
        assert_eq!(
            ran.result,
            Err(AiSessionCommandError::Invalid(PQ_SOURCE_NOT_SENT)),
            "{what}: the objection question must be refused"
        );
        assert_eq!(ran.calls, 0, "{what}: the provider was entered");
        assert!(
            ran.prompt.is_empty(),
            "{what}: the provider was sent a prompt"
        );
        assert_eq!(
            f.w.store.event_count(),
            ran.events_before,
            "{what}: the refused call recorded an event or a charge of its own"
        );
        assert!(
            f.w.store.holders_of(FRESH_ANSWER).is_empty(),
            "{what}: the model's text is stored somewhere"
        );
        assert!(
            f.w.store.answer_receipts().is_empty(),
            "{what}: a result receipt exists"
        );
        assert!(
            f.w.view(f.session_id).await.turns.is_empty(),
            "{what}: a turn was added"
        );
    }
}

#[tokio::test]
async fn private_question_requested_lineage_control_without_a_request_answers_the_objection_with_claim_and_revision_event(
) {
    let f = PqWorld::build(PqSetup {
        readable: true,
        change: PqChange::Revised,
        dispute: PqDispute::None,
    })
    .await;
    let objection = f.raise_objection().await;
    let ran = f.ask_selecting(Some(objection)).await;
    let what = "no request, objection on the claim whose cited original was revised";
    let turn = f.stored_turn(&ran, what).await;
    let provenance = turn.provenance.as_ref().unwrap();
    assert!(
        ran.prompt.contains(PQ_ROOTED_CLAIM),
        "{what}: the claim is not in the prompt"
    );
    let (raised_event, reason) = f.objection_record(objection);
    assert!(
        provenance.used_event_ids.contains(&raised_event),
        "{what}: the provenance does not record the objection"
    );
    assert!(
        provenance.used_content.contains(&reason),
        "{what}: the objection's reason is not recorded as used"
    );
    let changes = f.change_events();
    assert!(!changes.is_empty(), "{what}: the fixture revised M");
    assert!(
        changes
            .iter()
            .all(|event| provenance.used_event_ids.contains(event)),
        "{what}: the provenance does not record the revision event"
    );
    assert!(
        !ran.prompt.contains(PQ_WITHHELD_NOTICE),
        "{what}: a record was withheld without a request"
    );
}

#[tokio::test]
async fn private_question_requested_lineage_a_plain_citation_alone_refuses_no_objection_question() {
    let f = PqWorld::build(PqSetup {
        readable: true,
        change: PqChange::Nothing,
        dispute: PqDispute::None,
    })
    .await;
    let objection = f.raise_objection().await;
    f.request_up_front().await;
    let ran = f.ask_selecting(Some(objection)).await;
    let what = "requested before the question, objection on a plainly cited original";
    let turn = f.stored_turn(&ran, what).await;
    let provenance = turn.provenance.as_ref().unwrap();
    assert!(
        ran.prompt.contains(PQ_ROOTED_CLAIM),
        "{what}: the claim was withheld by a plain citation"
    );
    let (raised_event, reason) = f.objection_record(objection);
    assert!(
        provenance.used_event_ids.contains(&raised_event),
        "{what}: the provenance does not record the objection"
    );
    assert!(
        provenance.used_content.contains(&reason),
        "{what}: the objection's reason is not recorded as used"
    );
    assert!(
        !ran.prompt.contains(PQ_WITHHELD_NOTICE),
        "{what}: a record was withheld"
    );
}

// ── The share summary and an already requested lineage (8.39) ────────────
//
// The share summary assembles the same claim and dispute records as the
// private question. A claim whose cited original was revised or withdrawn
// puts that original's change event into the summary's provenance; when the
// deletion of that original was requested before the call, the record must be
// withheld (the existing withheld marker) before any body of it is read. The
// user's own selected answers and materials keep their refusals.

/// The `PqWorld` fixture plus a session of the owner with one answer that the
/// summary selects: unrelated to the original M, or, when `rooted_turn`, made
/// from M's change events.
struct SsWorld {
    pq: PqWorld,
    session_id: Uuid,
    turn: Made,
}

impl SsWorld {
    async fn build(setup: PqSetup, rooted_turn: bool) -> Self {
        let pq = PqWorld::build(setup).await;
        let inputs = if rooted_turn {
            by_events(pq.change_events())
        } else {
            used(Vec::new())
        };
        let (session_id, turn) = {
            let mut session = pq.w.session(OWNER, 1);
            let turn = session.turn(1, "An answer the owner kept", inputs).await;
            (session.id, turn)
        };
        Self {
            pq,
            session_id,
            turn,
        }
    }

    /// The owner's summary of `turns` and `materials`, through the real
    /// service, with a provider that keeps what it was sent.
    async fn compose(&self, turns: Vec<Uuid>, materials: Vec<Uuid>) -> Ran {
        let model = EchoingModel::new();
        let events_before = self.pq.w.store.event_count();
        let result = compose_summary_with_progress(
            &ports(&self.pq.w, &model),
            &person(OWNER),
            summarize(self.session_id, 0x7f11, turns, materials),
            &NoProgress,
        )
        .await;
        Ran {
            result,
            calls: model.calls(),
            events_before,
            fired: 0,
            prompt: model.prompt(),
        }
    }

    /// The summary of the one selected answer and no material.
    async fn compose_selected(&self) -> Ran {
        self.compose(vec![self.turn.answer.content_id], Vec::new())
            .await
    }

    /// The call was answered and stored: one provider call, a real prompt,
    /// one stored summary of the session that carries provenance and is not
    /// withheld.
    async fn stored_summary(&self, ran: &Ran, what: &str) -> SessionSummary {
        let summary = self.stored_summary_unread(ran, what).await;
        self.assert_readable(&summary, what).await;
        summary
    }

    /// The summary is not withheld at read time. Read-time masking (8.3) is
    /// no proof that nothing was sent or stored, so the callers that judge the
    /// provider input and the stored original check it after them.
    async fn assert_readable(&self, summary: &SessionSummary, what: &str) {
        assert!(
            !self
                .pq
                .w
                .impact(OWNER, self.session_id)
                .await
                .withholds(summary.output.content_id),
            "{what}: the stored summary reads as withheld"
        );
    }

    /// The stored text of the summary, read through the content store.
    async fn stored_body(&self, summary: &SessionSummary, what: &str) -> String {
        ContentStorePort::get(self.pq.w.store.as_ref(), &summary.output)
            .await
            .unwrap_or_else(|error| panic!("{what}: the summary body is unreadable: {error:?}"))
            .unwrap_or_else(|| panic!("{what}: the summary body is not stored"))
    }

    /// The stored summary text carries the claim over M.
    async fn assert_stored_claim(&self, summary: &SessionSummary, what: &str) {
        let body = self.stored_body(summary, what).await;
        assert!(
            body.contains(FRESH_ANSWER) && body.contains(PQ_ROOTED_CLAIM),
            "{what}: the stored summary does not carry the claim: {body}"
        );
    }

    /// `stored_summary` without the read-time check.
    async fn stored_summary_unread(&self, ran: &Ran, what: &str) -> SessionSummary {
        match &ran.result {
            Ok(result) => assert!(result.answer.is_some(), "{what}: no answer was returned"),
            Err(error) => panic!("{what}: the summary failed with {error:?}"),
        }
        assert_eq!(ran.calls, 1, "{what}: how often the provider was entered");
        assert!(
            ran.prompt.contains("Question: Question 1"),
            "{what}: the provider was not sent the selected answer"
        );
        let view = self.pq.w.view(self.session_id).await;
        assert_eq!(
            view.summaries.len(),
            1,
            "{what}: the summary is one stored summary"
        );
        let summary = view.summaries.into_iter().next().unwrap();
        assert!(
            summary.provenance.is_some(),
            "{what}: the stored summary has no provenance"
        );
        assert!(
            !self.pq.w.store.holders_of(FRESH_ANSWER).is_empty(),
            "{what}: the summary text is not stored"
        );
        summary
    }

    /// The claim over M was withheld before any body of it was read: the
    /// summary is stored and readable, and neither its prompt nor its
    /// provenance carries the claim or a change event of the requested
    /// original.
    async fn assert_rooted_claim_withheld(&self, ran: &Ran, what: &str) -> SessionSummary {
        let summary = self.stored_summary_unread(ran, what).await;
        let provenance = summary.provenance.as_ref().unwrap();
        assert!(
            !ran.prompt.contains(PQ_ROOTED_CLAIM),
            "{what}: the claim over the requested original is in the prompt"
        );
        let body = self.stored_body(&summary, what).await;
        assert!(
            body.contains(FRESH_ANSWER) && !body.contains(PQ_ROOTED_CLAIM),
            "{what}: the stored summary carries the claim over the requested original: {body}"
        );
        assert!(
            !ran.prompt.contains(VISIBLE_TEXT) && !ran.prompt.contains(REVISED_TEXT),
            "{what}: text of the requested original is in the prompt"
        );
        assert!(
            ran.prompt.contains(PQ_WITHHELD_NOTICE),
            "{what}: the prompt does not tell that a record was withheld"
        );
        let changes = self.pq.change_events();
        assert!(!changes.is_empty(), "{what}: the fixture changed M");
        assert!(
            provenance
                .used_event_ids
                .iter()
                .all(|event| !changes.contains(event)),
            "{what}: the provenance records the change event of the requested original"
        );
        let (claim_event, claim_refs) = self.pq.rooted_claim_record();
        assert!(
            !provenance.used_event_ids.contains(&claim_event),
            "{what}: the provenance records the claim over the requested original"
        );
        assert!(
            provenance
                .used_content
                .iter()
                .all(|content| !claim_refs.contains(content)),
            "{what}: the provenance references a body of the claim over the requested original"
        );
        self.assert_readable(&summary, what).await;
        summary
    }

    /// The provenance holds none of the recorded dispute events and the
    /// prompt none of the dispute text.
    fn assert_dispute_withheld(&self, ran: &Ran, summary: &SessionSummary, what: &str) {
        assert!(
            !ran.prompt.contains(PQ_DISPUTE_TEXT),
            "{what}: the dispute text is in the prompt"
        );
        let disputes = self.pq.pq_dispute_events();
        assert!(
            !disputes.is_empty(),
            "{what}: the fixture recorded a dispute"
        );
        let provenance = summary.provenance.as_ref().unwrap();
        assert!(
            provenance
                .used_event_ids
                .iter()
                .all(|event| !disputes.contains(event)),
            "{what}: the provenance records the dispute event"
        );
    }

    /// A selected input of the user is refused with exactly `expected`: no
    /// provider call, no event (so no charge), no stored text, receipt or
    /// summary, and the refusal names neither the original nor a deletion.
    async fn assert_refused(&self, ran: &Ran, expected: AiSessionCommandError, what: &str) {
        assert_eq!(ran.result, Err(expected), "{what}: the refusal");
        let shown = format!("{:?}", ran.result).to_lowercase();
        assert!(
            !shown.contains(&self.pq.original.to_string()) && !shown.contains("delet"),
            "{what}: the refusal discloses the material or the deletion: {shown}"
        );
        assert_eq!(ran.calls, 0, "{what}: the provider was entered");
        assert!(
            ran.prompt.is_empty(),
            "{what}: the provider was sent a prompt"
        );
        assert_eq!(
            self.pq.w.store.event_count(),
            ran.events_before,
            "{what}: the refused call recorded an event or a charge of its own"
        );
        assert!(
            self.pq.w.store.holders_of(FRESH_ANSWER).is_empty(),
            "{what}: the model's text is stored somewhere"
        );
        assert!(
            self.pq.w.store.answer_receipts().is_empty(),
            "{what}: a result receipt exists"
        );
        assert!(
            self.pq.w.view(self.session_id).await.summaries.is_empty(),
            "{what}: a summary was stored"
        );
    }
}

#[tokio::test]
async fn summary_requested_lineage_control_without_a_request_keeps_claim_dispute_and_change_event()
{
    let f = SsWorld::build(
        PqSetup {
            readable: true,
            change: PqChange::Revised,
            dispute: PqDispute::RootedAgainstOther,
        },
        false,
    )
    .await;
    let ran = f.compose_selected().await;
    let what = "no request, the cited original was revised";
    let summary = f.stored_summary(&ran, what).await;
    let provenance = summary.provenance.as_ref().unwrap();
    assert!(
        ran.prompt.contains(PQ_ROOTED_CLAIM),
        "{what}: the claim is not in the prompt"
    );
    assert!(
        ran.prompt.contains(PQ_DISPUTE_TEXT),
        "{what}: the dispute is not in the prompt"
    );
    assert!(
        !ran.prompt.contains(PQ_WITHHELD_NOTICE),
        "{what}: a record was withheld without a request"
    );
    let (claim_event, claim_refs) = f.pq.rooted_claim_record();
    assert!(
        provenance.used_content.contains(&claim_refs[0]),
        "{what}: the provenance does not reference the claim body"
    );
    assert!(
        provenance.used_event_ids.contains(&claim_event),
        "{what}: the provenance does not record the claim"
    );
    let changes = f.pq.change_events();
    assert!(!changes.is_empty(), "{what}: the fixture revised M");
    assert!(
        changes
            .iter()
            .all(|event| provenance.used_event_ids.contains(event)),
        "{what}: the provenance does not record the revision event"
    );
    let disputes = f.pq.pq_dispute_events();
    assert!(
        !disputes.is_empty(),
        "{what}: the fixture recorded a dispute"
    );
    assert!(
        disputes
            .iter()
            .all(|event| provenance.used_event_ids.contains(event)),
        "{what}: the provenance does not record the dispute"
    );
    f.pq.assert_other_claim_kept(&ran, what);
    f.assert_stored_claim(&summary, what).await;
}

#[tokio::test]
async fn summary_requested_lineage_a_revised_cited_original_withholds_the_claim() {
    let f = SsWorld::build(
        PqSetup {
            readable: true,
            change: PqChange::Revised,
            dispute: PqDispute::None,
        },
        false,
    )
    .await;
    f.pq.request_up_front().await;
    let ran = f.compose_selected().await;
    let what = "requested before the summary, the cited original was revised";
    f.assert_rooted_claim_withheld(&ran, what).await;
    f.pq.assert_other_claim_kept(&ran, what);
}

#[tokio::test]
async fn summary_requested_lineage_a_withdrawn_cited_original_withholds_the_claim() {
    let f = SsWorld::build(
        PqSetup {
            readable: true,
            change: PqChange::Withdrawn,
            dispute: PqDispute::None,
        },
        false,
    )
    .await;
    f.pq.request_up_front().await;
    let ran = f.compose_selected().await;
    let what = "requested before the summary, the cited original was withdrawn";
    f.assert_rooted_claim_withheld(&ran, what).await;
    f.pq.assert_other_claim_kept(&ran, what);
}

#[tokio::test]
async fn summary_requested_lineage_a_dispute_whose_first_claim_is_rooted_is_not_sent() {
    let f = SsWorld::build(
        PqSetup {
            readable: true,
            change: PqChange::Revised,
            dispute: PqDispute::RootedAgainstOther,
        },
        false,
    )
    .await;
    f.pq.request_up_front().await;
    let ran = f.compose_selected().await;
    let what = "requested before the summary, the rooted claim disputes another";
    let summary = f.assert_rooted_claim_withheld(&ran, what).await;
    f.assert_dispute_withheld(&ran, &summary, what);
    f.pq.assert_other_claim_kept(&ran, what);
}

#[tokio::test]
async fn summary_requested_lineage_a_dispute_whose_second_claim_is_rooted_is_not_sent() {
    let f = SsWorld::build(
        PqSetup {
            readable: true,
            change: PqChange::Revised,
            dispute: PqDispute::OtherAgainstRooted,
        },
        false,
    )
    .await;
    f.pq.request_up_front().await;
    let ran = f.compose_selected().await;
    let what = "requested before the summary, another claim disputes the rooted one";
    let summary = f.assert_rooted_claim_withheld(&ran, what).await;
    f.assert_dispute_withheld(&ran, &summary, what);
    f.pq.assert_other_claim_kept(&ran, what);
}

#[tokio::test]
async fn summary_requested_lineage_an_unrelated_perspective_is_still_sent_and_the_summary_stored() {
    let f = SsWorld::build(
        PqSetup {
            readable: true,
            change: PqChange::Revised,
            dispute: PqDispute::RootedAgainstOther,
        },
        false,
    )
    .await;
    f.pq.request_up_front().await;
    let ran = f.compose_selected().await;
    let what = "requested before the summary, an unrelated claim";
    let summary = f.assert_rooted_claim_withheld(&ran, what).await;
    f.pq.assert_other_claim_kept(&ran, what);
    // The claim over U is the only other claim of the fixture.
    let other_body =
        f.pq.w
            .store
            .events()
            .iter()
            .find_map(|recorded| match &recorded.event {
                DomainEvent::ClaimRecorded(claim) if claim.claim_id != f.pq.rooted_claim => {
                    Some(claim.body.clone())
                }
                _ => None,
            })
            .expect("the claim over U was recorded");
    assert!(
        summary
            .provenance
            .as_ref()
            .unwrap()
            .used_content
            .contains(&other_body),
        "{what}: the unrelated claim's body is not recorded as used"
    );
}

#[tokio::test]
async fn summary_requested_lineage_a_plain_citation_alone_hides_no_claim_and_refuses_nothing() {
    let f = SsWorld::build(
        PqSetup {
            readable: true,
            change: PqChange::Nothing,
            dispute: PqDispute::RootedAgainstOther,
        },
        false,
    )
    .await;
    f.pq.request_up_front().await;
    let ran = f.compose_selected().await;
    let what = "requested before the summary, the cited original never changed";
    let summary = f.stored_summary(&ran, what).await;
    f.assert_stored_claim(&summary, what).await;
    assert!(
        ran.prompt.contains(PQ_ROOTED_CLAIM),
        "{what}: the claim was withheld by a plain citation"
    );
    assert!(
        ran.prompt.contains(PQ_DISPUTE_TEXT),
        "{what}: the dispute was withheld by a plain citation"
    );
    f.pq.assert_other_claim_kept(&ran, what);
    assert!(
        !ran.prompt.contains(PQ_WITHHELD_NOTICE),
        "{what}: a record was withheld"
    );
}

#[tokio::test]
async fn summary_requested_lineage_an_original_the_asker_cannot_read_is_classified_by_a_real_prompt(
) {
    // The claim cites an original only its registrant reads. The asker sees
    // no change event of it (`visible_evidence_changes` skips an original the
    // asker may not read), so the claim record carries no lineage of it with
    // or without the request; the prompt below is the evidence.
    for requested in [false, true] {
        let f = SsWorld::build(
            PqSetup {
                readable: false,
                change: PqChange::Revised,
                dispute: PqDispute::None,
            },
            false,
        )
        .await;
        if requested {
            f.pq.request_up_front().await;
        }
        let ran = f.compose_selected().await;
        let what = format!("the asker cannot read M, requested: {requested}");
        let summary = f.stored_summary(&ran, &what).await;
        assert!(
            ran.prompt.contains(PQ_ROOTED_CLAIM),
            "{what}: the claim is not in the prompt"
        );
        f.pq.assert_other_claim_kept(&ran, &what);
        assert!(
            !ran.prompt.contains(VISIBLE_TEXT) && !ran.prompt.contains(REVISED_TEXT),
            "{what}: text of the original reached the prompt"
        );
        let changes = f.pq.change_events();
        assert!(!changes.is_empty(), "{what}: the fixture revised M");
        assert!(
            summary
                .provenance
                .as_ref()
                .unwrap()
                .used_event_ids
                .iter()
                .all(|event| !changes.contains(event)),
            "{what}: the provenance records a change event of an original the asker cannot read"
        );
    }
}

#[tokio::test]
async fn summary_requested_lineage_control_without_a_request_summarizes_an_answer_that_used_the_change_event(
) {
    let f = SsWorld::build(
        PqSetup {
            readable: true,
            change: PqChange::Revised,
            dispute: PqDispute::None,
        },
        true,
    )
    .await;
    let ran = f.compose_selected().await;
    f.stored_summary(
        &ran,
        "no request, the selected answer used the change event",
    )
    .await;
}

#[tokio::test]
async fn summary_requested_lineage_a_selected_answer_that_used_the_change_event_is_refused() {
    for change in [PqChange::Revised, PqChange::Withdrawn] {
        let f = SsWorld::build(
            PqSetup {
                readable: true,
                change,
                dispute: PqDispute::None,
            },
            true,
        )
        .await;
        f.pq.request_up_front().await;
        let ran = f.compose_selected().await;
        let what =
            format!("requested before the summary, a selected answer rooted in M, {change:?}");
        // The answer rests on a requested original, so the evidence-changed
        // check refuses it before any context is read; the text names neither
        // the original nor the deletion.
        f.assert_refused(
            &ran,
            AiSessionCommandError::Invalid(MessageCodeWire::EvidenceChanged),
            &what,
        )
        .await;
    }
}

#[tokio::test]
async fn summary_requested_lineage_a_selected_material_whose_deletion_was_requested_is_refused() {
    let f = SsWorld::build(
        PqSetup {
            readable: true,
            change: PqChange::Nothing,
            dispute: PqDispute::None,
        },
        false,
    )
    .await;
    f.pq.request_up_front().await;
    let ran = f
        .compose(vec![f.turn.answer.content_id], vec![f.pq.original])
        .await;
    let what = "requested before the summary, the material is selected next to an unrelated answer";
    f.assert_refused(&ran, AiSessionCommandError::Denied, what)
        .await;
}

// ── Stored copies that are neither the original nor an AI output: an export
// bundle that carries the original and every generated draft version whose
// lineage names it ───────────────────────────────────────────────────────

/// The two kinds of stored copy, named as rows so each test states what a
/// request must list.
const BUNDLE_KIND: &str = "ExportBundleCopy";
const DRAFT_KIND: &str = "GeneratedDraftBody";

fn kind_name(kind: RemovalKind) -> String {
    format!("{kind:?}")
}

fn is_stored_copy(kind: RemovalKind) -> bool {
    matches!(
        kind,
        RemovalKind::ExportBundleCopy | RemovalKind::GeneratedDraftBody
    )
}

/// The listed stored copies as `(kind name, content id, version)`, one row per
/// listed reference.
fn listed_copies(targets: &RemovalTargets) -> BTreeSet<(String, Uuid, u64)> {
    targets
        .targets()
        .iter()
        .filter(|target| is_stored_copy(target.kind))
        .flat_map(|target| {
            target
                .content
                .iter()
                .map(move |content| (kind_name(target.kind), content.content_id, content.version))
        })
        .collect()
}

fn row(kind: &str, reference: &ContentRef) -> (String, Uuid, u64) {
    (kind.to_owned(), reference.content_id, reference.version)
}

fn text(reference: &ContentRef, body: &str) -> ContentWrite {
    ContentWrite {
        reference: reference.clone(),
        body: body.into(),
    }
}

fn lineage_entry(
    source: LineageSource,
    content: Option<ContentRef>,
    source_id: Option<Uuid>,
) -> LineageEntry {
    LineageEntry {
        section: DraftSection::PremisesAndEvidence,
        source,
        event_id: id(0xD0FF),
        content,
        source_id,
        related_id: None,
        version: Some(1),
        state: None,
        member: None,
        statement: None,
    }
}

/// A lineage entry that names `material` as evidence, with its title.
fn cites(material: Uuid, title: &ContentRef) -> LineageEntry {
    lineage_entry(LineageSource::Evidence, Some(title.clone()), Some(material))
}

/// A lineage entry that names no material but carries a stored text.
fn names(content: ContentRef) -> LineageEntry {
    lineage_entry(LineageSource::OfficialWording, Some(content), None)
}

fn draft_event(
    w: &World,
    version: u64,
    body: &ContentRef,
    lineage: Vec<LineageEntry>,
) -> DomainEvent {
    DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(DraftGenerated {
        topic_id: w.topic,
        version,
        kind: GeneratedArtifactKind::Prd,
        generated_by: id(OWNER),
        generated_topic_version: 1,
        official_event_id: id(0xD0EE),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 1,
        body: body.clone(),
        lineage,
    }))
}

/// A regenerated version: each part as `(section, the draft number that
/// rendered it, its lineage)`.
fn regenerated_event(
    w: &World,
    version: u64,
    body: &ContentRef,
    parts: Vec<(DraftSection, u64, Vec<LineageEntry>)>,
) -> DomainEvent {
    DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftPartsRegenerated(
        DraftPartsRegenerated {
            topic_id: w.topic,
            version,
            base_version: version - 1,
            kind: GeneratedArtifactKind::Prd,
            regenerated_by: id(OWNER),
            generated_topic_version: 1,
            body: body.clone(),
            parts: parts
                .into_iter()
                .map(|(section, rendered_version, lineage)| DraftPart {
                    section,
                    basis: PartBasis {
                        rendered_version,
                        topic_version: 1,
                        official_event_id: id(0xD0EE),
                        official_version: 1,
                        wording_version: 1,
                        official_topic_version: 1,
                    },
                    lineage,
                })
                .collect(),
            causes: Vec::new(),
        },
    ))
}

fn concept_item(concept: u64) -> ExportedItem {
    ExportedItem::Concept {
        concept,
        meanings: vec![ExportedMeaning {
            meaning: concept,
            version: 1,
        }],
    }
}

fn concept_event(w: &World, concept: u64, sources: Vec<ConceptSource>) -> DomainEvent {
    DomainEvent::Concept(ConceptEvent::ConceptCreated(ConceptCreated {
        topic_id: w.topic,
        topic_version: 1,
        concept,
        meaning: concept,
        version: 1,
        term: reference(0xD200 + u128::from(concept)),
        text: reference(0xD300 + u128::from(concept)),
        author: id(OWNER),
        sources,
    }))
}

fn export_event(
    w: &World,
    number: u64,
    items: Vec<ExportedItem>,
    bundle: &ContentRef,
) -> DomainEvent {
    let base = 0xD400 + u128::from(number) * 10;
    DomainEvent::Delivery(DeliveryEvent::HandoffExported(HandoffExported {
        export: number,
        topic_id: w.topic,
        exported_by: id(OWNER),
        topic_version: 1,
        schema_version: 1,
        bundle_sha256: "ab".repeat(32),
        bundle: bundle.clone(),
        target: reference(base + 2),
        purpose: reference(base + 3),
        items,
        inputs: vec![ExportInput {
            event_id: id(0xAAA0 + u128::from(number)),
            content: None,
        }],
    }))
}

impl World {
    fn stream_len(&self, stream: Uuid) -> u64 {
        self.store
            .events()
            .iter()
            .filter(|recorded| recorded.header.stream_id == stream)
            .count() as u64
    }

    /// Appends one fixture event at the stream's current version.
    async fn append_next(
        &self,
        stream: Uuid,
        event: DomainEvent,
        writes: Vec<ContentWrite>,
    ) -> Uuid {
        self.append(stream, self.stream_len(stream), OWNER, event, writes)
            .await
    }
}

/// The ledger of one topic with a material M and an unrelated material, and
/// every stored copy of M's text the request must list or leave alone.
struct Copies {
    w: World,
    m: Uuid,
    cause: Uuid,
    /// The bundles: of the concept citing M, of a concept citing nothing, of
    /// the first draft (M is its evidence) and of a draft that is not about M.
    citing: ContentRef,
    plain: ContentRef,
    of_draft: ContentRef,
    of_other_draft: ContentRef,
    /// The draft bodies: generated (evidence M), regenerated (M only in a
    /// part it copied), generated (a lineage text on M's list), and two
    /// drafts that name another material.
    generated: ContentRef,
    regenerated: ContentRef,
    by_text: ContentRef,
    other_generated: ContentRef,
    other_regenerated: ContentRef,
}

const CITING_BUNDLE: &str = "Bundle of the concept citing Original M text title";
const PLAIN_BUNDLE: &str = "Bundle of a concept with no source";
const OTHER_DRAFT_BUNDLE: &str = "Bundle of another draft";
const OTHER_GENERATED_BODY: &str = "Draft four about Unrelated U text title";
const OTHER_REGENERATED_BODY: &str = "Draft five about Unrelated U text title";

async fn copies() -> Copies {
    let w = World::new().await;
    let m = w.register(OWNER, "Topic members", "Original M text").await;
    let u = w.register(OWNER, "Topic members", "Unrelated U text").await;
    let (title_m, title_u) = (w.title(m), w.title(u));
    let drafts = generated_artifact_stream_id(w.topic);

    let generated = reference(0xD001);
    let first = w
        .append_next(
            drafts,
            draft_event(&w, 1, &generated, vec![cites(m, &title_m)]),
            vec![text(&generated, "Draft one carries Original M text title")],
        )
        .await;
    let regenerated = reference(0xD002);
    w.append_next(
        drafts,
        regenerated_event(
            &w,
            2,
            &regenerated,
            vec![
                (
                    DraftSection::OfficialDecision,
                    2,
                    vec![names(reference(0xD0A0))],
                ),
                (
                    DraftSection::PremisesAndEvidence,
                    1,
                    vec![cites(m, &title_m)],
                ),
            ],
        ),
        vec![text(
            &regenerated,
            "Draft two carries Original M text title",
        )],
    )
    .await;
    let by_text = reference(0xD003);
    w.append_next(
        drafts,
        draft_event(&w, 3, &by_text, vec![names(w.body(m, 1))]),
        vec![text(&by_text, "Draft three carries the body of M")],
    )
    .await;
    let other_generated = reference(0xD004);
    let other = w
        .append_next(
            drafts,
            draft_event(&w, 4, &other_generated, vec![cites(u, &title_u)]),
            vec![text(&other_generated, OTHER_GENERATED_BODY)],
        )
        .await;
    let other_regenerated = reference(0xD005);
    w.append_next(
        drafts,
        regenerated_event(
            &w,
            5,
            &other_regenerated,
            vec![
                (
                    DraftSection::OfficialDecision,
                    5,
                    vec![names(reference(0xD0A0))],
                ),
                (
                    DraftSection::PremisesAndEvidence,
                    4,
                    vec![cites(u, &title_u)],
                ),
            ],
        ),
        vec![text(&other_regenerated, OTHER_REGENERATED_BODY)],
    )
    .await;

    let concepts = concept_stream_id(w.topic);
    w.append_next(
        concepts,
        concept_event(
            &w,
            1,
            vec![ConceptSource::Material {
                material_id: m,
                version: 1,
            }],
        ),
        vec![],
    )
    .await;
    w.append_next(concepts, concept_event(&w, 2, vec![]), vec![])
        .await;

    let delivery = delivery_stream_id(w.topic);
    let bundle = |number: u128| reference(0xD400 + number * 10 + 1);
    let draft_item = |version: u64, draft_event_id: Uuid| ExportedItem::ArtifactDraft {
        kind: GeneratedArtifactKind::Prd,
        version,
        draft_event_id,
    };
    for (number, items, body) in [
        (1u64, vec![concept_item(1)], CITING_BUNDLE),
        (2, vec![concept_item(2)], PLAIN_BUNDLE),
        (3, vec![draft_item(1, first)], "Bundle of the first draft"),
        (4, vec![draft_item(4, other)], OTHER_DRAFT_BUNDLE),
    ] {
        let stored = bundle(u128::from(number));
        w.append_next(
            delivery,
            export_event(&w, number, items, &stored),
            vec![text(&stored, body)],
        )
        .await;
    }

    w.send(OWNER, 0x7101, delete(m)).await.unwrap();
    let cause = w.request_event(m);
    Copies {
        w,
        m,
        cause,
        citing: bundle(1),
        plain: bundle(2),
        of_draft: bundle(3),
        of_other_draft: bundle(4),
        generated,
        regenerated,
        by_text,
        other_generated,
        other_regenerated,
    }
}

impl Copies {
    async fn trace(&self) -> RemovalTargets {
        RemovalTargets::trace(&self.w.snapshot().await, self.w.store.as_ref(), self.cause)
            .await
            .unwrap()
            .expect("the request is in the ledger")
    }
}

#[tokio::test]
async fn stored_derivative_the_bundles_and_every_draft_version_that_carry_the_original_are_listed()
{
    let c = copies().await;
    let targets = c.trace().await;
    assert_eq!(
        listed_copies(&targets),
        BTreeSet::from([
            row(BUNDLE_KIND, &c.citing),
            row(BUNDLE_KIND, &c.of_draft),
            row(DRAFT_KIND, &c.generated),
            row(DRAFT_KIND, &c.regenerated),
            row(DRAFT_KIND, &c.by_text),
        ]),
        "the export of a concept citing M, the export of an affected draft, the generated \
         and regenerated versions naming M and the version carrying a listed text; no \
         unrelated export or draft"
    );
    for target in targets
        .targets()
        .iter()
        .filter(|target| is_stored_copy(target.kind))
    {
        assert_eq!(target.content.len(), 1, "one stored reference per copy");
        assert_eq!(
            (
                target.material_id,
                target.material_version,
                target.cause_event_id,
                target.owner
            ),
            (c.m, targets.requested_version(), c.cause, id(OWNER))
        );
        assert!(target.blob.is_none());
    }
    let seen = |viewer: u128| {
        targets
            .visible_to(id(viewer))
            .into_iter()
            .filter(|target| is_stored_copy(target.kind))
            .count()
    };
    assert_eq!(
        (seen(OWNER), seen(MEMBER), seen(0xbeef)),
        (5, 5, 0),
        "the readers of the original see them, a stranger sees none"
    );
}

#[tokio::test]
async fn stored_derivative_an_unrelated_export_and_draft_keep_their_bodies_when_the_rest_is_erased()
{
    let c = copies().await;
    let targets = c.trace().await;
    let report = erase_requested(c.w.store.as_ref(), &targets).await;
    assert!(report.texts_removed());
    let removed = [
        c.citing.clone(),
        c.of_draft.clone(),
        c.generated.clone(),
        c.regenerated.clone(),
        c.by_text.clone(),
    ];
    for reference in &removed {
        assert_eq!(
            c.w.store.get(reference).await.unwrap(),
            None,
            "{reference:?} is still stored"
        );
    }
    let records = c.w.store.erased(&removed).await.unwrap();
    assert_eq!(records.len(), removed.len());
    assert!(records
        .iter()
        .all(|record| record.cause_event_id == c.cause));
    for (reference, body) in [
        (&c.plain, PLAIN_BUNDLE),
        (&c.of_other_draft, OTHER_DRAFT_BUNDLE),
        (&c.other_generated, OTHER_GENERATED_BODY),
        (&c.other_regenerated, OTHER_REGENERATED_BODY),
    ] {
        assert_eq!(
            c.w.store.get(reference).await.unwrap().as_deref(),
            Some(body),
            "{reference:?} changed"
        );
    }
    // The ledger keeps every export and draft event.
    let events = c.w.store.events();
    for (stream, count) in [
        (delivery_stream_id(c.w.topic), 4),
        (generated_artifact_stream_id(c.w.topic), 5),
    ] {
        assert_eq!(
            events
                .iter()
                .filter(|recorded| recorded.header.stream_id == stream)
                .count(),
            count
        );
    }
}

/// A content store that cannot remove one reference while `fail` is set.
struct FailsFor {
    inner: Arc<MemoryCommitPort>,
    failing: ContentRef,
    fail: AtomicBool,
}

#[async_trait]
impl ContentStorePort for FailsFor {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.inner.get(reference).await
    }
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError> {
        self.inner.attachment(material_id, version).await
    }
    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError> {
        self.inner.reserve_attachment(reservation).await
    }
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.inner
            .claim_expired_reservations(now_micros, limit)
            .await
    }
    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError> {
        self.inner.finish_reclaim(key).await
    }
    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError> {
        self.inner.reservation(key).await
    }
}

#[async_trait]
impl ContentEraserPort for FailsFor {
    async fn erase(
        &self,
        cause_event_id: Uuid,
        references: &[ContentRef],
    ) -> Result<(), PortError> {
        if self.fail.load(Ordering::SeqCst) && references.contains(&self.failing) {
            return Err(PortError::Unavailable("injected erase failure".into()));
        }
        self.inner.erase(cause_event_id, references).await
    }
    async fn answer_receipt_bodies(
        &self,
        references: &[ContentRef],
    ) -> Result<Vec<ContentRef>, PortError> {
        self.inner.answer_receipt_bodies(references).await
    }
    async fn erased(&self, references: &[ContentRef]) -> Result<Vec<ErasedContent>, PortError> {
        self.inner.erased(references).await
    }
    async fn reserved_uploads(
        &self,
        material_id: Uuid,
    ) -> Result<Vec<AttachmentReservation>, PortError> {
        self.inner.reserved_uploads(material_id).await
    }
}

#[tokio::test]
async fn stored_derivative_a_failed_erase_stays_unconfirmed_and_the_retry_converges() {
    let c = copies().await;
    let targets = c.trace().await;
    let store = FailsFor {
        inner: c.w.store.clone(),
        failing: c.citing.clone(),
        fail: AtomicBool::new(true),
    };
    let report = erase_requested(&store, &targets).await;
    let unconfirmed: Vec<_> = report
        .targets
        .iter()
        .filter(|target| target.state != TargetState::Removed)
        .map(|target| (kind_name(target.kind), target.state))
        .collect();
    assert_eq!(
        unconfirmed,
        vec![(
            BUNDLE_KIND.to_owned(),
            TargetState::Unconfirmed(Unconfirmed::EraseFailed)
        )],
        "only the bundle that could not be removed is unconfirmed"
    );
    assert!(!report.texts_removed());
    assert!(c.w.store.get(&c.citing).await.unwrap().is_some());

    store.fail.store(false, Ordering::SeqCst);
    let retried = erase_requested(&store, &c.trace().await).await;
    assert!(retried.texts_removed(), "the retry converges");
    assert_eq!(c.w.store.get(&c.citing).await.unwrap(), None);
}

#[tokio::test]
async fn stored_derivative_a_topic_without_exports_or_drafts_lists_no_stored_copy() {
    let w = World::new().await;
    let m = w.register(OWNER, "Topic members", "Original M text").await;
    w.send(OWNER, 0x7102, delete(m)).await.unwrap();
    let targets = RemovalTargets::trace(&w.snapshot().await, w.store.as_ref(), w.request_event(m))
        .await
        .unwrap()
        .unwrap();
    assert!(listed_copies(&targets).is_empty());
    assert_eq!(
        targets
            .targets()
            .iter()
            .map(|target| target.kind)
            .collect::<Vec<_>>(),
        vec![RemovalKind::OriginalText]
    );
}

#[tokio::test]
async fn stored_derivative_a_delivery_state_that_cannot_be_folded_is_an_error_not_no_exports() {
    let w = World::new().await;
    let m = w.register(OWNER, "Topic members", "Original M text").await;
    w.send(OWNER, 0x7103, delete(m)).await.unwrap();
    // An export on a stream that is not the topic's delivery stream: a
    // storage fault the fold refuses.
    let bundle = reference(0xD501);
    w.append(
        id(0xD5F0),
        0,
        OWNER,
        export_event(&w, 1, vec![concept_item(1)], &bundle),
        vec![text(&bundle, "Bundle")],
    )
    .await;
    let result =
        RemovalTargets::trace(&w.snapshot().await, w.store.as_ref(), w.request_event(m)).await;
    assert!(
        result.is_err(),
        "a delivery state that cannot be read is not 'no exports'"
    );
}

#[tokio::test]
async fn stored_derivative_a_concept_state_that_cannot_be_folded_is_an_error_not_no_exports() {
    let w = World::new().await;
    let m = w.register(OWNER, "Topic members", "Original M text").await;
    w.send(OWNER, 0x7104, delete(m)).await.unwrap();
    let bundle = reference(0xD601);
    w.append_next(
        delivery_stream_id(w.topic),
        export_event(&w, 1, vec![concept_item(1)], &bundle),
        vec![text(&bundle, "Bundle")],
    )
    .await;
    // A concept event on a stream that is not the topic's concept stream.
    w.append(id(0xD6F0), 0, OWNER, concept_event(&w, 1, vec![]), vec![])
        .await;
    let result =
        RemovalTargets::trace(&w.snapshot().await, w.store.as_ref(), w.request_event(m)).await;
    assert!(
        result.is_err(),
        "a concept state that cannot be read is not 'no exports'"
    );
}

// ── The provider dispatch re-checks what the request carries (8.41) ─────────
//
// A deletion request or a share stop of a material of the built request, that
// commits after the admission and before the provider is entered, refuses the
// call at the dispatch: charged (`CallConflict`), no provider call, nothing
// recorded. A change that nothing in the request depends on does not.

impl HiddenRoot {
    async fn debited(&self) -> u32 {
        self.w.view(self.session_id).await.state.questions_used
    }

    /// The call ended at the dispatch: charged once, the provider never
    /// entered, nothing of it recorded.
    async fn assert_stopped_at_dispatch(&self, outcome: &Outcome, what: &str) {
        assert_eq!(outcome.fired, 1, "{what}: the change landed");
        assert_eq!(
            outcome.result,
            Err(AiSessionCommandError::CallConflict),
            "{what}: the charged refusal"
        );
        assert_eq!(outcome.calls, 0, "{what}: the provider was never entered");
        assert_eq!(self.debited().await, 1, "{what}: the debit is kept");
        self.assert_nothing_recorded(what).await;
    }
}

#[tokio::test]
async fn dispatch_recheck_a_deletion_after_admission_calls_no_provider_for_a_question() {
    let f = HiddenRoot::new().await;
    let outcome = f
        .question(Some((Window::AfterAdmission, delete(f.m))))
        .await;
    f.assert_stopped_at_dispatch(&outcome, "question").await;
}

/// The production recording wrapper forwards the re-check: through it a
/// deletion after the admission still stops the call before the provider.
#[tokio::test]
async fn dispatch_recheck_holds_through_the_recording_commit_port() {
    let f = HiddenRoot::new().await;
    let landing = f.landing(Some((Window::AfterAdmission, delete(f.m))));
    let hook = Arc::new(AfterAdmission::new(&f.w, &landing, None));
    let recording = RecordingCommitPort::new(hook, f.w.recorder.clone());
    let model = CountingModel {
        calls: AtomicUsize::new(0),
    };
    let result = ask_question_with_progress(
        &AiSessionModelPorts {
            commit: &recording,
            workbench: &*landing,
            ..ports(&f.w, &model)
        },
        &person(OWNER),
        AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: f.session_id,
            command_id: id(0x7d01),
            question: "What follows from the earlier answer?".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "gpt-6-luna",
            input_budget: Some(12_000),
        },
        &*landing,
    )
    .await;
    assert_eq!(
        landing.fired.load(Ordering::SeqCst),
        1,
        "the request landed"
    );
    assert_eq!(result, Err(AiSessionCommandError::CallConflict));
    assert_eq!(model.calls.load(Ordering::SeqCst), 0, "no provider call");
    assert_eq!(f.debited().await, 1, "the debit is kept");
    f.assert_nothing_recorded("question through the recording port")
        .await;
}

#[tokio::test]
async fn dispatch_recheck_a_deletion_after_admission_calls_no_provider_for_a_summary() {
    let f = HiddenRoot::new().await;
    let outcome = f.summary(Some((Window::AfterAdmission, delete(f.m)))).await;
    f.assert_stopped_at_dispatch(&outcome, "summary").await;
}

#[tokio::test]
async fn dispatch_recheck_a_share_stop_after_admission_calls_no_provider_for_a_question() {
    // A private question depends on a shared material through the claim
    // records of its prompt: a claim of the owner over the shared original
    // pins the share's stream. (The copy turn of `HiddenRoot` alone records
    // only a deletion root; it names no material the question is made from.)
    const SHARED_CLAIM: &str = "Claim over the shared original";
    async fn ask(f: &HiddenRoot, stop: Option<Uuid>) -> (Outcome, AnyModel) {
        let landing = f.landing(None);
        let hook = AfterAdmission::new(&f.w, &landing, stop);
        let model = AnyModel::new();
        let events_before = f.w.store.event_count();
        let result = ask_question_with_progress(
            &AiSessionModelPorts {
                commit: &hook,
                workbench: &*landing,
                ..ports(&f.w, &model)
            },
            &person(OWNER),
            AskQuestionRequest {
                answer_language: ideapot_application::AnswerLanguage::English,
                session_id: f.session_id,
                command_id: id(0x7d01),
                question: "What follows from the earlier answer?".into(),
                objection_id: None,
                facilitation_mode: None,
                model_id: "gpt-6-luna",
                input_budget: Some(12_000),
            },
            &*landing,
        )
        .await;
        let outcome = Outcome {
            result,
            calls: model.calls(),
            events_before,
            fired: landing.fired.load(Ordering::SeqCst),
        };
        (outcome, model)
    }
    async fn fixture() -> (HiddenRoot, Uuid) {
        let f = HiddenRoot::new().await;
        let share = share_material_to_owner(&f.w, f.m).await;
        OtherWorld::cite(&f.w, OWNER, SHARED_CLAIM, f.m).await;
        (f, share)
    }

    let (control, _) = fixture().await;
    let (answered, model) = ask(&control, None).await;
    assert_eq!((answered.fired, answered.calls), (0, 1), "control");
    assert!(
        model.prompt().contains(SHARED_CLAIM),
        "control: the claim over the shared original is in the prompt"
    );
    assert!(answered.result.expect("control answers").answer.is_some());

    let (f, share) = fixture().await;
    let (outcome, model) = ask(&f, Some(share)).await;
    assert_eq!(model.calls(), 0, "the provider was never entered");
    f.assert_stopped_at_dispatch(&outcome, "question").await;
}

#[tokio::test]
async fn dispatch_recheck_a_share_stop_after_admission_calls_no_provider_for_a_summary() {
    let control = HiddenRoot::new().await;
    share_material_to_owner(&control.w, control.m).await;
    let answered = control.summary_with(None, None, vec![control.m]).await;
    assert_eq!((answered.fired, answered.calls), (0, 1), "control");
    assert!(answered.result.expect("control answers").answer.is_some());

    let f = HiddenRoot::new().await;
    let share = share_material_to_owner(&f.w, f.m).await;
    let outcome = f.summary_with(None, Some(share), vec![f.m]).await;
    f.assert_stopped_at_dispatch(&outcome, "summary").await;
}

#[tokio::test]
async fn dispatch_recheck_an_unrelated_change_after_admission_still_calls_the_provider_once() {
    for index in 0..3 {
        let f = HiddenRoot::new().await;
        let (what, action) = f.harmless().remove(index);
        let asked = f.question(Some((Window::AfterAdmission, action))).await;
        assert_eq!((asked.fired, asked.calls), (1, 1), "question, {what}");
        assert!(
            asked
                .result
                .unwrap_or_else(|error| panic!("question, {what}: {error}"))
                .answer
                .is_some(),
            "question, {what}"
        );

        let g = HiddenRoot::new().await;
        let (what, action) = g.harmless().remove(index);
        let summarized = g.summary(Some((Window::AfterAdmission, action))).await;
        assert_eq!(
            (summarized.fired, summarized.calls),
            (1, 1),
            "summary, {what}"
        );
        assert!(
            summarized
                .result
                .unwrap_or_else(|error| panic!("summary, {what}: {error}"))
                .answer
                .is_some(),
            "summary, {what}"
        );
        assert_eq!(g.w.view(g.session_id).await.summaries.len(), 1, "{what}");
    }
}

#[tokio::test]
async fn dispatch_recheck_the_stop_of_an_unrelated_share_still_calls_the_provider_once() {
    let f = HiddenRoot::new().await;
    let share = share_material_to_owner(&f.w, f.u).await;
    let asked = f.question_with(None, None, Some(share)).await;
    assert_eq!((asked.fired, asked.calls), (1, 1), "question");
    assert!(asked.result.expect("question answers").answer.is_some());

    let g = HiddenRoot::new().await;
    let share = share_material_to_owner(&g.w, g.u).await;
    let summarized = g.summary_with(None, Some(share), vec![]).await;
    assert_eq!((summarized.fired, summarized.calls), (1, 1), "summary");
    assert!(summarized.result.expect("summary answers").answer.is_some());
}

#[tokio::test]
async fn dispatch_recheck_a_deletion_after_admission_calls_no_provider_for_the_other_services() {
    for service in [
        OtherService::ClaimDraft,
        OtherService::BreadthDepth,
        OtherService::Automatic,
    ] {
        let f = OtherWorld::build(service, false).await;
        let ran = f
            .call(Some((Window::AfterAdmission, delete(f.visible))))
            .await;
        f.assert_refused(
            &ran,
            Window::AfterAdmission,
            &format!("{service:?}, after admission"),
        )
        .await;
    }
}

#[tokio::test]
async fn dispatch_recheck_an_unrelated_change_after_admission_fails_no_other_service() {
    for service in [
        OtherService::ClaimDraft,
        OtherService::BreadthDepth,
        OtherService::Automatic,
    ] {
        assert_nothing_fenced_in(service, &[Window::AfterAdmission]).await;
    }
}

#[tokio::test]
async fn dispatch_recheck_a_share_stop_after_admission_calls_no_provider_for_breadth_depth_and_automatic(
) {
    for service in [OtherService::BreadthDepth, OtherService::Automatic] {
        let control = OtherWorld::build(service, false).await;
        let shared = control
            .w
            .register(MEMBER, "Only me", "Shared original S text")
            .await;
        share_material_to_owner(&control.w, shared).await;
        let ran = control.call(None).await;
        control
            .assert_answered(&ran, &format!("{service:?}, control"))
            .await;

        let f = OtherWorld::build(service, false).await;
        let shared =
            f.w.register(MEMBER, "Only me", "Shared original S text")
                .await;
        let share = share_material_to_owner(&f.w, shared).await;
        let ran = f.call_with(f.visible, None, Some(share)).await;
        f.assert_refused(
            &ran,
            Window::AfterAdmission,
            &format!("{service:?}, the share stops after admission"),
        )
        .await;
    }
}
