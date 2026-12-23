// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Version-pinned understanding, independent stance, and authorization-first reads.
#![allow(clippy::unwrap_used, clippy::expect_used)]

use async_trait::async_trait;
use ideapot_application::{
    ports::realtime::{EventScope, SequencedEvent},
    services::{
        access::NotificationDecision as N,
        understanding::{handle_understanding, TopicUnderstandingService, UnderstandingReads},
    },
    testkit::{commit_memory::MemoryCommitPort, conformance::persistence::CommitStage},
    *,
};
use ideapot_kernel::hashchain::{Actor, ActorKind, EventHeader};
use ideapot_wire::MessageCodeWire;
use ideapot_wire::RefusalFieldWire;
use ideapot_wire::{
    understanding::*,
    workbench::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire},
};
use parking_lot::Mutex;
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

struct Ids(AtomicU64);
impl IdPort for Ids {
    fn next_event_id(&self) -> ideapot_kernel::hashchain::EventId {
        // Deterministic v7-shaped fixture id: fixed 48-bit timestamp + counter.
        Uuid::from_u128(
            0x018f_1cd1_5f65_7000_8000_0000_0000_0000
                | u128::from(self.0.fetch_add(1, Ordering::SeqCst)),
        )
    }
    fn next_uuid(&self) -> Uuid {
        Uuid::from_u128(u128::from(self.0.fetch_add(1, Ordering::SeqCst)) + 1000)
    }
}
struct Clock;
impl ClockPort for Clock {
    fn now_millis(&self) -> i64 {
        1_700_000_000_000
    }
    fn freeze(&self) {}
    fn unfreeze(&self) {}
    fn is_frozen(&self) -> bool {
        false
    }
    fn has_window_elapsed(&self, _: i64, _: i64) -> bool {
        false
    }
}
fn principal(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}
struct Fixture {
    store: Arc<MemoryCommitPort>,
    ids: Arc<Ids>,
    owner: Uuid,
    member: Uuid,
    topic: Uuid,
}
impl Fixture {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        let ids = Arc::new(Ids(AtomicU64::new(1)));
        let owner = Uuid::from_u128(1);
        let member = Uuid::from_u128(2);
        store.set_handle(owner, "junho");
        store.set_handle(member, "jimin");
        let topic = handle_open_topic(
            store.as_ref(),
            ids.as_ref(),
            &Clock,
            &principal(owner),
            OpenTopicRequest {
                command_id: ids.next_uuid(),
                title: "Understanding topic".into(),
                purpose: "Compare interpretations".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        let fixture = Self {
            store,
            ids,
            owner,
            member,
            topic,
        };
        fixture.membership(member, MembershipAction::Admit).await;
        fixture
    }
    async fn membership(&self, member_id: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            self.ids.as_ref(),
            &Clock,
            &principal(self.owner),
            MembershipRequest {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                member_id,
                action,
            },
        )
        .await
        .unwrap();
    }
    fn service(&self) -> TopicUnderstandingService {
        TopicUnderstandingService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            Arc::new(Clock),
            None,
        )
    }
    fn request(&self, action: UnderstandingActionWire) -> UnderstandingCommandWire {
        UnderstandingCommandWire {
            command_id: self.ids.next_uuid(),
            topic_id: self.topic,
            action,
        }
    }
    async fn retry(
        &self,
        who: Uuid,
        request: UnderstandingCommandWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            self.ids.as_ref(),
            &Clock,
            &principal(who),
            request,
        )
        .await
    }
    async fn execute(
        &self,
        who: Uuid,
        action: UnderstandingActionWire,
    ) -> Result<WorkbenchResultWire, WorkbenchError> {
        self.retry(who, self.request(action)).await
    }
    async fn question(&self, who: Uuid, question: &str) -> Uuid {
        self.execute(
            who,
            UnderstandingActionWire::PoseKeyQuestion {
                question: question.into(),
            },
        )
        .await
        .unwrap()
        .target_id
    }
    async fn version(&self) -> u64 {
        self.service()
            .read(self.owner, self.topic)
            .await
            .unwrap()
            .topic_version
    }
    async fn workbench(&self, action: WorkbenchActionWire) -> WorkbenchResultWire {
        ideapot_application::services::workbench::handle_workbench(
            ideapot_application::WorkbenchCommandPorts {
                commit: self.store.as_ref(),
                reads: self.store.clone(),
                access: self.store.clone(),
                blobs: &ideapot_application::testkit::blob_memory::MemoryBlobStore::new(),
                content_store: self.store.as_ref(),
                extraction: &ideapot_application::testkit::extraction_stub::StubExtractionPort::new(
                ),
                ids: self.ids.as_ref(),
                clock: &Clock,
            },
            &principal(self.owner),
            WorkbenchCommandWire {
                command_id: self.ids.next_uuid(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .unwrap()
    }
    async fn material(&self) -> Uuid {
        self.workbench(WorkbenchActionWire::RegisterMaterial {
            filename: "memo.md".into(),
            title: "Pilot prep meeting memo".into(),
            body: "Original evidence".into(),
            audience: "Topic members".into(),
            original_location: None,
            source_revision: None,
            authored_at_micros: None,
            attachment: None,
            interpretation: None,
            position: None,
            offline: None,
        })
        .await
        .target_id
    }
    async fn revise(&self, material_id: Uuid, version: u64, reason: &str) {
        self.workbench(WorkbenchActionWire::ReviseMaterial {
            material_id,
            version,
            filename: "memo.md".into(),
            body: format!("Evidence version {}", version + 1),
            reason: reason.into(),
            attachment: None,
            interpretation: None,
            position: None,
        })
        .await;
    }
}
fn answer(question_id: Uuid, text: &str, meaning_unclear: bool) -> KeyQuestionAnswerInputWire {
    KeyQuestionAnswerInputWire {
        question_id,
        answer: text.into(),
        meaning_unclear,
    }
}
fn check(
    version: u64,
    answers: Vec<KeyQuestionAnswerInputWire>,
    reason: &str,
) -> UnderstandingActionWire {
    UnderstandingActionWire::RecordAlignment {
        topic_version: version,
        answers,
        reason: reason.into(),
        personal: None,
    }
}
fn stance(version: u64, position: &str, reason: &str, audience: &str) -> UnderstandingActionWire {
    UnderstandingActionWire::RecordStance {
        topic_version: version,
        position: position.into(),
        reason: reason.into(),
        audience: audience.into(),
    }
}

#[tokio::test]
async fn questions_are_ordered_shared_content_references_and_advance_the_topic_head() {
    let f = Fixture::new().await;
    let initial = f.version().await;
    let first = f.question(f.owner, "  What is the goal?  ").await;
    assert_eq!(f.version().await, initial + 1);
    let second = f.question(f.member, "What remains uncertain?").await;
    let owner = f.service().read(f.owner, f.topic).await.unwrap();
    let member = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(owner, member);
    assert_eq!(owner.schema_version, 1);
    assert_eq!(owner.topic_id, f.topic);
    assert_eq!(owner.topic_version, initial + 2);
    assert_eq!(owner.read_at_micros, 1_700_000_000_000_000);
    assert_eq!(
        owner
            .key_questions
            .iter()
            .map(|q| q.question_id)
            .collect::<Vec<_>>(),
        vec![first, second]
    );
    assert_eq!(owner.key_questions[0].question, "  What is the goal?  ");
    assert_eq!(owner.key_questions[0].posed_by, "junho");
    assert_eq!(owner.key_questions[1].posed_by, "jimin");
    assert_eq!(
        owner.key_questions[0].posed_at_micros,
        1_700_000_000_000_000
    );
    assert!(owner.my_checks.is_empty());
    assert!(owner.my_stances.is_empty());
    assert!(owner.shared_stances.is_empty());
    for recorded in f.store.events() {
        if let DomainEvent::TopicKeyQuestionPosed(event) = &recorded.event {
            assert_eq!(recorded.header.stream_id, f.topic);
            assert_eq!(event.schema_version, 1);
            let body = f.store.get(&event.question).await.unwrap().unwrap();
            assert!(!String::from_utf8_lossy(recorded.header.payload.as_bytes()).contains(&body));
        }
    }
}

#[tokio::test]
async fn outcomes_normalize_all_questions_and_keep_stance_and_alignment_independent() {
    let f = Fixture::new().await;
    // Stance does not require any questions or previous understanding check.
    let early = f
        .execute(
            f.owner,
            stance(f.version().await, "Support", "Initial stance", "Holder"),
        )
        .await
        .unwrap()
        .target_id;
    assert!(f
        .service()
        .read(f.owner, f.topic)
        .await
        .unwrap()
        .my_checks
        .is_empty());
    let first = f.question(f.owner, "First question").await;
    let second = f.question(f.member, "Second question").await;
    let version = f.version().await;
    let held = f
        .execute(
            f.owner,
            check(
                version,
                vec![answer(second, "Second answer", false)],
                "Partial understanding",
            ),
        )
        .await
        .unwrap()
        .target_id;
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    let partial = &view.my_checks[0];
    assert_eq!(partial.alignment_id, held);
    assert_eq!(partial.outcome, "Held");
    assert_eq!(partial.topic_version, version);
    assert_eq!(partial.answers.len(), 2);
    assert_eq!(partial.answers[0].question_id, first);
    assert_eq!(partial.answers[0].question, "First question");
    assert_eq!(partial.answers[0].answer, None);
    assert!(!partial.answers[0].meaning_unclear);
    assert_eq!(partial.answers[1].answer.as_deref(), Some("Second answer"));
    assert_eq!(view.my_stances[0].stance_id, early);
    let unclear = f
        .execute(
            f.owner,
            check(
                version,
                vec![
                    answer(second, "Second answer", false),
                    answer(first, "First answer", true),
                ],
                "Still unclear",
            ),
        )
        .await
        .unwrap()
        .target_id;
    let blank = f
        .execute(
            f.owner,
            check(
                version,
                vec![
                    answer(first, " \n\t ", false),
                    answer(second, "Second answer", false),
                ],
                "Blank is unanswered",
            ),
        )
        .await
        .unwrap()
        .target_id;
    let aligned = f
        .execute(
            f.owner,
            check(
                version,
                vec![
                    answer(second, "  Second answer  ", false),
                    answer(first, " First answer ", false),
                ],
                "  I understand despite uncertainty  ",
            ),
        )
        .await
        .unwrap()
        .target_id;
    let checks_before = f.service().read(f.owner, f.topic).await.unwrap().my_checks;
    assert_eq!(
        checks_before
            .iter()
            .map(|c| c.alignment_id)
            .collect::<Vec<_>>(),
        vec![aligned, blank, unclear, held]
    );
    assert_eq!(
        checks_before
            .iter()
            .map(|c| c.outcome.as_str())
            .collect::<Vec<_>>(),
        vec!["Aligned", "Held", "Held", "Held"]
    );
    assert_eq!(checks_before[1].answers[0].answer, None);
    assert!(checks_before[2].answers[0].meaning_unclear);
    assert_eq!(
        checks_before[0].reason,
        "  I understand despite uncertainty  "
    );
    assert_eq!(checks_before[0].recorded_at_micros, 1_700_000_000_000_000);
    assert_eq!(
        checks_before[0]
            .answers
            .iter()
            .map(|a| a.question_id)
            .collect::<Vec<_>>(),
        vec![first, second]
    );
    assert_eq!(
        checks_before[0].answers[0].answer.as_deref(),
        Some(" First answer ")
    );
    assert_eq!(
        checks_before[0].answers[1].answer.as_deref(),
        Some("  Second answer  ")
    );
    let oppose = f
        .execute(
            f.owner,
            stance(version, "Oppose", "Risks remain", "TopicMembers"),
        )
        .await
        .unwrap()
        .target_id;
    let undecided = f
        .execute(
            f.owner,
            stance(version, "Undecided", "Private deliberation", "Holder"),
        )
        .await
        .unwrap()
        .target_id;
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(
        view.topic_version, version,
        "personal streams must not advance the topic head"
    );
    assert_eq!(view.my_checks, checks_before);
    assert_eq!(
        view.my_stances
            .iter()
            .map(|s| s.stance_id)
            .collect::<Vec<_>>(),
        vec![undecided, oppose, early]
    );
    assert_eq!(view.my_stances[0].position, "Undecided");
    assert_eq!(view.my_stances[1].position, "Oppose");
    assert_eq!(view.my_stances[1].audience, "TopicMembers");
    let stances_before = view.my_stances;
    f.execute(f.owner, check(version, vec![], "Held again independently"))
        .await
        .unwrap();
    assert_eq!(
        f.service().read(f.owner, f.topic).await.unwrap().my_stances,
        stances_before
    );
    let member = f.service().read(f.member, f.topic).await.unwrap();
    assert!(
        member.my_checks.is_empty(),
        "another person's answers do not establish alignment"
    );
    assert!(member.my_stances.is_empty());
    assert_eq!(member.shared_stances.len(), 1);
    let shared = &member.shared_stances[0];
    assert_eq!(shared.stance_id, oppose);
    assert_eq!(shared.member, "junho");
    assert_eq!(shared.position, "Oppose");
    assert_eq!(shared.reason, "Risks remain");
    assert_eq!(shared.topic_version, version);
    assert_eq!(shared.recorded_at_micros, 1_700_000_000_000_000);
    for recorded in f.store.events() {
        match &recorded.event {
            DomainEvent::AlignmentRecorded(event) => {
                assert_eq!(recorded.header.stream_id, event.alignment_id);
                assert_eq!(event.member, f.owner);
                assert_eq!(event.topic_version, version);
                assert!(f.store.get(&event.reason).await.unwrap().is_some());
                assert!(!String::from_utf8_lossy(recorded.header.payload.as_bytes())
                    .contains("First answer"));
            }
            DomainEvent::StanceRecorded(event) => {
                assert_eq!(recorded.header.stream_id, event.stance_id);
                assert_eq!(event.member, f.owner);
                assert!(!String::from_utf8_lossy(recorded.header.payload.as_bytes())
                    .contains("Private deliberation"));
            }
            _ => {}
        }
    }
}

#[tokio::test]
async fn empty_input_missing_choices_and_no_questions_are_rejected_without_commits() {
    let f = Fixture::new().await;
    let version = f.version().await;
    for action in [
        UnderstandingActionWire::PoseKeyQuestion {
            question: " \n\t ".into(),
        },
        check(version, vec![], "Cannot align without questions"),
        stance(version, "Support", " \t ", "Holder"),
        stance(version, "", "Choose a position", "Holder"),
        stance(version, "Agree", "Unsupported position", "Holder"),
        stance(version, "Support", "Choose visibility", ""),
        stance(version, "Support", "Unsupported visibility", "Public"),
    ] {
        let before = f.store.event_count();
        assert!(matches!(
            f.execute(f.owner, action).await,
            Err(WorkbenchError::Invalid(_))
        ));
        assert_eq!(f.store.event_count(), before);
    }
    let question = f.question(f.owner, "Required question").await;
    let before = f.store.event_count();
    assert_eq!(
        f.execute(
            f.owner,
            check(
                f.version().await,
                vec![answer(question, "Answer", false)],
                " \n "
            )
        )
        .await,
        Err(WorkbenchError::Invalid(MessageCodeWire::Required {
            field: RefusalFieldWire::AlignmentReason
        }))
    );
    assert_eq!(f.store.event_count(), before);
    assert_eq!(
        f.execute(
            f.owner,
            UnderstandingActionWire::PoseKeyQuestion {
                question: " ".into()
            }
        )
        .await,
        Err(WorkbenchError::Invalid(MessageCodeWire::Required {
            field: RefusalFieldWire::KeyQuestion
        }))
    );
    assert_eq!(f.store.event_count(), before);
}

#[tokio::test]
async fn unknown_duplicate_and_foreign_question_answers_share_one_generic_error() {
    let f = Fixture::new().await;
    let question = f.question(f.owner, "Own question").await;
    let other_topic = handle_open_topic(
        f.store.as_ref(),
        f.ids.as_ref(),
        &Clock,
        &principal(f.owner),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Other topic".into(),
            purpose: "Separate question set".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    let mut foreign_request = f.request(UnderstandingActionWire::PoseKeyQuestion {
        question: "Foreign question".into(),
    });
    foreign_request.topic_id = other_topic;
    let foreign_question = f.retry(f.owner, foreign_request).await.unwrap().target_id;
    let version = f.version().await;
    let mut errors = Vec::new();
    for answers in [
        vec![answer(
            Uuid::from_u128(999_999),
            "Secret unknown answer",
            false,
        )],
        vec![answer(foreign_question, "Secret foreign answer", false)],
        vec![
            answer(question, "First", false),
            answer(question, "Duplicate", true),
        ],
    ] {
        let before = f.store.event_count();
        let error = f
            .execute(f.owner, check(version, answers, "Preserve this draft"))
            .await
            .unwrap_err();
        assert!(matches!(error, WorkbenchError::Invalid(_)));
        errors.push(error);
        assert_eq!(f.store.event_count(), before);
    }
    assert!(errors.windows(2).all(|pair| pair[0] == pair[1]));
    let rendered = errors[0].to_string();
    assert!(!rendered.contains("Secret"));
    assert!(!rendered.contains(&question.to_string()));
    assert!(!rendered.contains(&foreign_question.to_string()));
}

#[tokio::test]
async fn stale_submissions_commit_nothing_and_old_alignment_keeps_its_recorded_version() {
    let f = Fixture::new().await;
    let first = f.question(f.owner, "Original question").await;
    let old_version = f.version().await;
    let recorded = f
        .execute(
            f.owner,
            check(
                old_version,
                vec![answer(first, "Original answer", false)],
                "Original understanding",
            ),
        )
        .await
        .unwrap()
        .target_id;
    f.question(f.member, "New context question").await;
    let before = f.store.event_count();
    for action in [
        check(
            old_version,
            vec![answer(first, "Stale draft", false)],
            "Retain alignment draft",
        ),
        stance(old_version, "Oppose", "Retain stance draft", "TopicMembers"),
    ] {
        let error = f.execute(f.owner, action).await.unwrap_err();
        assert_eq!(error, WorkbenchError::Conflict);
        assert_eq!(
            error.to_string(),
            ideapot_wire::refusal_token(MessageCodeWire::ContextChanged)
        );
        assert_eq!(f.store.event_count(), before);
    }
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert_eq!(view.topic_version, old_version + 1);
    assert_eq!(view.my_checks.len(), 1);
    assert_eq!(view.my_checks[0].alignment_id, recorded);
    assert_eq!(view.my_checks[0].topic_version, old_version);
    assert_eq!(view.my_checks[0].outcome, "Aligned");
    assert_eq!(
        view.my_checks[0].answers.len(),
        1,
        "old records must not acquire new questions"
    );
    assert!(view.my_stances.is_empty());
}

struct ContentSpy {
    store: Arc<MemoryCommitPort>,
    reads: Mutex<Vec<Uuid>>,
}
#[async_trait]
impl ContentStorePort for ContentSpy {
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
        self.reads.lock().push(reference.content_id);
        self.store.get(reference).await
    }
}

#[tokio::test]
async fn private_checks_and_stances_are_filtered_before_content_reads_or_metadata_serialization() {
    let f = Fixture::new().await;
    let question = f.question(f.owner, "Visible question").await;
    let version = f.version().await;
    let alignment = f
        .execute(
            f.owner,
            check(
                version,
                vec![answer(question, "SECRET_OWNER_ANSWER", false)],
                "SECRET_OWNER_ALIGNMENT_REASON",
            ),
        )
        .await
        .unwrap()
        .target_id;
    let private = f
        .execute(
            f.owner,
            stance(version, "Undecided", "SECRET_OWNER_STANCE_REASON", "Holder"),
        )
        .await
        .unwrap()
        .target_id;
    let shared = f
        .execute(
            f.owner,
            stance(version, "Oppose", "Visible shared reason", "TopicMembers"),
        )
        .await
        .unwrap()
        .target_id;
    let member_check = f
        .execute(
            f.member,
            check(version, vec![], "SECRET_MEMBER_ALIGNMENT_REASON"),
        )
        .await
        .unwrap()
        .target_id;
    let member_stance = f
        .execute(
            f.member,
            stance(version, "Support", "SECRET_MEMBER_STANCE_REASON", "Holder"),
        )
        .await
        .unwrap()
        .target_id;
    for (reader, denied_ids, denied_text) in [
        (
            f.member,
            vec![alignment, private],
            vec![
                "SECRET_OWNER_ANSWER",
                "SECRET_OWNER_ALIGNMENT_REASON",
                "SECRET_OWNER_STANCE_REASON",
                "Undecided",
                "Aligned",
            ],
        ),
        (
            f.owner,
            vec![member_check, member_stance],
            vec![
                "SECRET_MEMBER_ALIGNMENT_REASON",
                "SECRET_MEMBER_STANCE_REASON",
                "Support",
            ],
        ),
    ] {
        let private_refs: Vec<_> = f
            .store
            .events()
            .iter()
            .flat_map(|recorded| match &recorded.event {
                DomainEvent::AlignmentRecorded(event)
                    if denied_ids.contains(&event.alignment_id) =>
                {
                    let mut refs = vec![event.reason.content_id];
                    refs.extend(
                        event
                            .answers
                            .iter()
                            .filter_map(|a| a.answer.as_ref().map(|r| r.content_id)),
                    );
                    refs
                }
                DomainEvent::StanceRecorded(event) if denied_ids.contains(&event.stance_id) => {
                    vec![event.reason.content_id]
                }
                _ => vec![],
            })
            .collect();
        assert!(!private_refs.is_empty());
        let spy = Arc::new(ContentSpy {
            store: f.store.clone(),
            reads: Mutex::new(vec![]),
        });
        let view = TopicUnderstandingService::new(
            f.store.clone(),
            f.store.clone(),
            spy.clone(),
            Arc::new(Clock),
            None,
        )
        .read(reader, f.topic)
        .await
        .unwrap();
        let serialized = serde_json::to_string(&view).unwrap();
        for id in denied_ids {
            assert!(!serialized.contains(&id.to_string()));
        }
        for text in denied_text {
            assert!(!serialized.contains(text), "private value {text} leaked");
        }
        let reads = spy.reads.lock();
        assert!(
            !reads.is_empty(),
            "the content spy must observe authorized reads"
        );
        assert!(reads.iter().all(|id| !private_refs.contains(id)));
        if reader == f.member {
            assert_eq!(view.my_checks.len(), 1);
            assert_eq!(view.my_checks[0].alignment_id, member_check);
            assert_eq!(view.my_stances.len(), 1);
            assert_eq!(view.my_stances[0].stance_id, member_stance);
            assert_eq!(view.shared_stances.len(), 1);
            assert_eq!(view.shared_stances[0].stance_id, shared);
        } else {
            assert_eq!(view.my_checks.len(), 1);
            assert_eq!(view.my_stances.len(), 2);
            assert!(view.shared_stances.is_empty());
        }
    }
}

#[tokio::test]
async fn missing_denied_and_removed_topics_have_identical_errors_without_content_reads() {
    let f = Fixture::new().await;
    let question = f.question(f.member, "Member's question").await;
    let version = f.version().await;
    let requests = [
        f.request(check(
            version,
            vec![answer(question, "Private answer", false)],
            "Private reason",
        )),
        f.request(stance(version, "Support", "Private stance", "Holder")),
    ];
    for request in &requests {
        f.retry(f.member, request.clone()).await.unwrap();
    }
    f.membership(f.member, MembershipAction::Remove).await;
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(vec![]),
    });
    let service = TopicUnderstandingService::new(
        f.store.clone(),
        f.store.clone(),
        spy.clone(),
        Arc::new(Clock),
        None,
    );
    let before = f.store.event_count();
    for request in requests {
        assert_eq!(
            f.retry(f.member, request).await,
            Err(WorkbenchError::NotFound)
        );
        assert_eq!(f.store.event_count(), before);
    }
    for who in [f.member, Uuid::from_u128(3)] {
        for topic in [f.topic, Uuid::from_u128(999)] {
            assert_eq!(
                service.read(who, topic).await,
                Err(WorkbenchError::NotFound)
            );
            for action in [
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "Forbidden question".into(),
                },
                check(version, vec![], "Forbidden check"),
                stance(version, "Support", "Forbidden stance", "Holder"),
            ] {
                let mut request = f.request(action);
                request.topic_id = topic;
                assert_eq!(f.retry(who, request).await, Err(WorkbenchError::NotFound));
                assert_eq!(f.store.event_count(), before);
            }
        }
    }
    assert!(spy.reads.lock().is_empty());
}

#[tokio::test]
async fn retries_preserve_receipts_and_each_command_appends_only_one_event() {
    for command in 0..3 {
        let f = Fixture::new().await;
        let question = f.question(f.owner, "Retry question").await;
        let version = f.version().await;
        let action = match command {
            0 => UnderstandingActionWire::PoseKeyQuestion {
                question: "Retryable question".into(),
            },
            1 => check(
                version,
                vec![answer(question, "Retryable answer", false)],
                "Retryable check",
            ),
            _ => stance(version, "Oppose", "Retryable stance", "Holder"),
        };
        let request = f.request(action);
        let before = f.store.event_count();
        let first = f.retry(f.member, request.clone()).await.unwrap();
        assert_eq!(f.store.event_count(), before + 1);
        let count = f.store.event_count();
        // A later topic head must not make a committed command's retry stale.
        f.question(f.owner, "Concurrent later question").await;
        assert_eq!(f.retry(f.member, request.clone()).await.unwrap(), first);
        assert_eq!(f.store.event_count(), count + 1);
        let mut changed = request;
        match &mut changed.action {
            UnderstandingActionWire::PoseKeyQuestion { question } => question.push_str(" changed"),
            UnderstandingActionWire::RecordAlignment { reason, .. }
            | UnderstandingActionWire::RecordStance { reason, .. } => reason.push_str(" changed"),
        }
        assert_eq!(
            f.retry(f.member, changed).await,
            Err(WorkbenchError::Conflict)
        );
        assert_eq!(f.store.event_count(), count + 1);
    }
}

#[tokio::test]
async fn failed_commits_remain_atomic_and_the_same_request_can_be_retried() {
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let f = Fixture::new().await;
        let question = f.question(f.owner, "Atomic check question").await;
        let request = f.request(check(
            f.version().await,
            vec![answer(question, "Atomic answer", false)],
            "Atomic reason",
        ));
        let before = f.store.event_count();
        f.store.fail_next_commit_at(stage);
        assert_eq!(
            f.retry(f.owner, request.clone()).await,
            Err(WorkbenchError::Unavailable)
        );
        assert_eq!(f.store.event_count(), before);
        assert!(f
            .service()
            .read(f.owner, f.topic)
            .await
            .unwrap()
            .my_checks
            .is_empty());
        let first = f.retry(f.owner, request.clone()).await.unwrap();
        assert_eq!(f.retry(f.owner, request).await.unwrap(), first);
        assert_eq!(f.store.event_count(), before + 1);
    }
}

#[tokio::test]
async fn concurrent_context_or_membership_changes_reject_the_entire_command_batch() {
    for command in 0..3 {
        for remove_writer in [false, true] {
            let f = Arc::new(Fixture::new().await);
            let question = f.question(f.owner, "Race question").await;
            let version = f.version().await;
            let action = match command {
                0 => UnderstandingActionWire::PoseKeyQuestion {
                    question: "Racing question".into(),
                },
                1 => check(
                    version,
                    vec![answer(question, "Racing answer", false)],
                    "Racing check",
                ),
                _ => stance(version, "Oppose", "Racing stance", "TopicMembers"),
            };
            let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
            let writer = f.clone();
            let pending = tokio::spawn(async move { writer.execute(writer.member, action).await });
            hold.wait_held().await;
            if remove_writer {
                f.membership(f.member, MembershipAction::Remove).await;
            } else {
                f.question(f.owner, "Concurrent context question").await;
            }
            let before = f.store.event_count();
            hold.release();
            assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
            assert_eq!(f.store.event_count(), before);
            let view = f.service().read(f.owner, f.topic).await.unwrap();
            assert!(view.my_checks.is_empty());
            assert!(view.shared_stances.is_empty());
            assert!(view
                .key_questions
                .iter()
                .all(|q| q.question != "Racing question"));
        }
    }
}

#[tokio::test]
async fn held_command_conflicts_when_a_fresh_stream_event_lands_on_the_topic() {
    let f = Arc::new(Fixture::new().await);
    let version = f.version().await;
    let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
    let writer = f.clone();
    let pending = tokio::spawn(async move {
        writer
            .execute(
                writer.member,
                stance(version, "Support", "Guard race stance", "TopicMembers"),
            )
            .await
    });
    hold.wait_held().await;
    // Same-topic event on a fresh, undeclared stream: no expected version in
    // the held batch changes, so only the topic guard can reject the batch.
    let stream = Uuid::from_u128(9000);
    let event = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: f.topic,
        material_id: Some(Uuid::from_u128(9001)),
        material_version: Some(1),
        cause: None,
        advanced_by: f.owner,
    });
    f.store
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![ExpectedStreamVersion {
                stream_id: stream,
                version: 0,
            }],
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: f.ids.next_event_id(),
                    causation_id: Uuid::from_u128(9002),
                    correlation_id: Uuid::from_u128(9002),
                    actor: Actor {
                        kind: ActorKind::Human,
                        id: f.owner.to_string(),
                    },
                    recorded_at: 1,
                    stream_id: stream,
                    payload: canonicalize(&event),
                },
                event,
            }],
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key: IdempotencyKey {
                    principal_id: f.owner,
                    command_type: "FreshStreamRace".into(),
                    scope_marker: f.topic.to_string(),
                    key: f.ids.next_uuid(),
                },
                request_digest: [0; 32],
                result_bytes: vec![],
            },
        })
        .await
        .unwrap();
    let before = f.store.event_count();
    hold.release();
    assert_eq!(pending.await.unwrap(), Err(WorkbenchError::Conflict));
    assert_eq!(f.store.event_count(), before);
    let view = f.service().read(f.owner, f.topic).await.unwrap();
    assert!(view.shared_stances.is_empty());
    assert!(view.my_checks.is_empty());
}

#[tokio::test]
async fn notifications_follow_each_records_audience_and_current_membership() {
    let f = Fixture::new().await;
    let question = f.question(f.owner, "Notification question").await;
    let version = f.version().await;
    f.execute(
        f.owner,
        check(
            version,
            vec![answer(question, "Private notification answer", false)],
            "Private notification reason",
        ),
    )
    .await
    .unwrap();
    f.execute(
        f.owner,
        stance(
            version,
            "Undecided",
            "Private stance notification",
            "Holder",
        ),
    )
    .await
    .unwrap();
    f.execute(
        f.owner,
        stance(
            version,
            "Oppose",
            "Shared stance notification",
            "TopicMembers",
        ),
    )
    .await
    .unwrap();
    let page: Vec<SequencedEvent> = f
        .store
        .load_events_after_global(LedgerPosition::ZERO, &EventScope::All)
        .await
        .unwrap()
        .events
        .into_iter()
        .filter(|e| {
            matches!(
                e.recorded.event,
                DomainEvent::TopicKeyQuestionPosed(_)
                    | DomainEvent::AlignmentRecorded(_)
                    | DomainEvent::StanceRecorded(_)
            )
        })
        .collect();
    assert_eq!(page.len(), 4);
    let reads =
        Arc::new(ideapot_application::testkit::notification_reads::NotificationReads::default());
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    reads.topics.lock().insert(f.topic, snapshot);
    let access = AccessService::new(reads.clone());
    assert_eq!(
        access.notifications(f.owner, &page).await.unwrap(),
        vec![
            Some((N::Topic, f.topic)),
            Some((N::Understanding, f.topic)),
            Some((N::Understanding, f.topic)),
            Some((N::Understanding, f.topic))
        ]
    );
    assert_eq!(
        access.notifications(f.member, &page).await.unwrap(),
        vec![
            Some((N::Topic, f.topic)),
            None,
            None,
            Some((N::Understanding, f.topic))
        ]
    );
    assert_eq!(
        access
            .notifications(Uuid::from_u128(3), &page)
            .await
            .unwrap(),
        vec![None; 4]
    );
    f.membership(f.member, MembershipAction::Remove).await;
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    reads.topics.lock().insert(f.topic, snapshot);
    assert_eq!(
        access.notifications(f.member, &page).await.unwrap(),
        vec![None; 4],
        "historical events cannot restore revoked access"
    );
}

#[tokio::test]
async fn concurrent_identical_commands_share_the_receipt_and_append_once() {
    for command in 0..3 {
        let f = Arc::new(Fixture::new().await);
        let question = f.question(f.owner, "Concurrent retry question").await;
        let version = f.version().await;
        let action = match command {
            0 => UnderstandingActionWire::PoseKeyQuestion {
                question: "Concurrent identical question".into(),
            },
            1 => check(
                version,
                vec![answer(question, "Concurrent identical answer", false)],
                "Concurrent identical check",
            ),
            _ => stance(version, "Oppose", "Concurrent identical stance", "Holder"),
        };
        let request = f.request(action);
        let before = f.store.event_count();
        let hold = f.store.hold_next_commit_at(CommitStage::TransactionCommit);
        let writer = f.clone();
        let first_request = request.clone();
        let first = tokio::spawn(async move { writer.retry(writer.owner, first_request).await });
        hold.wait_held().await;
        let retrying = f.clone();
        let second = tokio::spawn(async move { retrying.retry(retrying.owner, request).await });
        hold.release();
        let receipt = first.await.unwrap().unwrap();
        assert_eq!(second.await.unwrap().unwrap(), receipt);
        assert_eq!(f.store.event_count(), before + 1);
    }
}

#[tokio::test]
async fn invalidations_attach_to_own_records_and_preserve_history_after_rechecking() {
    let f = Fixture::new().await;
    let material = f.material().await;
    let question = f.question(f.owner, "What needs checking?").await;
    let old_version = f.version().await;
    let old = f
        .execute(
            f.member,
            check(
                old_version,
                vec![answer(question, "Original", false)],
                "Original reason",
            ),
        )
        .await
        .unwrap()
        .target_id;
    f.question(f.owner, "A later question").await;
    let version = f.version().await;
    let affected = f
        .execute(
            f.member,
            check(
                version,
                vec![answer(question, "Still understood", false)],
                "Affected reason",
            ),
        )
        .await
        .unwrap()
        .target_id;
    f.execute(
        f.member,
        stance(version, "Oppose", "Independent stance", "Holder"),
    )
    .await
    .unwrap();
    f.revise(material, 1, "The meeting evidence was corrected")
        .await;
    let view = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(view.topic_version, version + 1);
    assert_eq!(view.my_checks.len(), 2);
    assert_eq!(view.my_checks[0].alignment_id, affected);
    assert_eq!(view.my_checks[0].reason, "Affected reason");
    assert_eq!(
        view.my_checks[0].answers[0].answer.as_deref(),
        Some("Still understood")
    );
    assert_eq!(view.my_checks[0].topic_version, version);
    let invalidation = view.my_checks[0].invalidation.clone().unwrap();
    assert_eq!(invalidation.topic_version, version + 1);
    assert_eq!(invalidation.material_id, material);
    assert_eq!(invalidation.material_title, "Pilot prep meeting memo");
    assert_eq!(
        (invalidation.previous_version, invalidation.version),
        (1, 2)
    );
    assert_eq!(invalidation.reason, "The meeting evidence was corrected");
    assert_eq!(view.my_checks[1].alignment_id, old);
    assert_eq!(view.my_checks[1].topic_version, old_version);
    assert!(view.my_checks[1].invalidation.is_none());
    assert_eq!(view.my_stances[0].reason, "Independent stance");
    assert_eq!(view.my_stances[0].topic_version, version);

    // A later revision must not replace the original invalidation's cause.
    f.revise(material, 2, "A second correction").await;
    let current = f.version().await;
    let rechecked = f
        .execute(f.member, check(current, vec![], "Checked again"))
        .await
        .unwrap()
        .target_id;
    let view = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(
        view.my_checks
            .iter()
            .map(|check| check.alignment_id)
            .collect::<Vec<_>>(),
        vec![rechecked, affected, old]
    );
    assert_eq!(view.my_checks[0].topic_version, current);
    assert!(view.my_checks[0].invalidation.is_none());
    assert_eq!(view.my_checks[1].invalidation.as_ref(), Some(&invalidation));
    assert!(view.my_checks[2].invalidation.is_none());
}

#[tokio::test]
async fn invalidation_causes_are_private_even_when_the_material_is_shared() {
    let f = Fixture::new().await;
    let material = f.material().await;
    let question = f.question(f.owner, "Shared question").await;
    let alignment = f
        .execute(
            f.member,
            check(
                f.version().await,
                vec![answer(question, "PRIVATE_ANSWER", false)],
                "PRIVATE_REASON",
            ),
        )
        .await
        .unwrap()
        .target_id;
    f.revise(material, 1, "PRIVATE_INVALIDATION_CAUSE").await;
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(vec![]),
    });
    let service = TopicUnderstandingService::new(
        f.store.clone(),
        f.store.clone(),
        spy.clone(),
        Arc::new(Clock),
        None,
    );
    let owner = service.read(f.owner, f.topic).await.unwrap();
    assert!(owner.my_checks.is_empty());
    let serialized = serde_json::to_string(&owner).unwrap();
    for value in [
        alignment.to_string(),
        material.to_string(),
        "Pilot prep meeting memo".into(),
        "PRIVATE_ANSWER".into(),
        "PRIVATE_REASON".into(),
        "PRIVATE_INVALIDATION_CAUSE".into(),
    ] {
        assert!(!serialized.contains(&value), "private value {value} leaked");
    }
    let protected_refs: Vec<_> = f
        .store
        .events()
        .iter()
        .flat_map(|recorded| match &recorded.event {
            DomainEvent::MaterialRegistered(event) => {
                vec![event.title.content_id, event.body.content_id]
            }
            DomainEvent::MaterialRevised(event) => {
                vec![event.reason.content_id, event.body.content_id]
            }
            DomainEvent::AlignmentRecorded(event) => {
                let mut refs = vec![event.reason.content_id];
                refs.extend(
                    event
                        .answers
                        .iter()
                        .filter_map(|a| a.answer.as_ref().map(|r| r.content_id)),
                );
                refs
            }
            _ => vec![],
        })
        .collect();
    assert!(!spy.reads.lock().is_empty());
    assert!(spy
        .reads
        .lock()
        .iter()
        .all(|id| !protected_refs.contains(id)));
    let member = service.read(f.member, f.topic).await.unwrap();
    assert_eq!(member.my_checks[0].alignment_id, alignment);
    assert_eq!(
        member.my_checks[0].invalidation.as_ref().unwrap().reason,
        "PRIVATE_INVALIDATION_CAUSE"
    );
}

struct SnapshotReads(WorkbenchSnapshot);
#[async_trait]
impl WorkbenchReadPort for SnapshotReads {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        Ok((self.0.access.facts.topic_id == topic_id).then(|| self.0.clone()))
    }
}

#[tokio::test]
async fn invisible_material_causes_are_filtered_before_title_and_reason_reads() {
    let f = Fixture::new().await;
    let material = f.material().await;
    f.question(f.owner, "Visible question").await;
    f.execute(f.member, check(f.version().await, vec![], "My check"))
        .await
        .unwrap();
    f.revise(material, 1, "HIDDEN_REVISION_REASON").await;
    let mut snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    let mut protected_refs = Vec::new();
    // Exercise the read boundary with inaccessible evidence; the write API
    // intentionally does not permit revising registrant-only materials.
    for recorded in &mut snapshot.events {
        match &mut recorded.event {
            DomainEvent::MaterialRegistered(event) => {
                event.audience = ideapot_domain::source::MaterialAudience::Registrant;
                protected_refs.push(event.title.content_id);
                protected_refs.push(event.body.content_id);
            }
            DomainEvent::MaterialRevised(event) => {
                protected_refs.push(event.reason.content_id);
                protected_refs.push(event.body.content_id);
            }
            _ => {}
        }
    }
    let spy = Arc::new(ContentSpy {
        store: f.store.clone(),
        reads: Mutex::new(vec![]),
    });
    let view = TopicUnderstandingService::new(
        Arc::new(SnapshotReads(snapshot)),
        f.store.clone(),
        spy.clone(),
        Arc::new(Clock),
        None,
    )
    .read(f.member, f.topic)
    .await
    .unwrap();
    assert_eq!(view.my_checks.len(), 1);
    assert!(view.my_checks[0].invalidation.is_none());
    assert_eq!(
        view.my_checks[0].invalidation_reasons,
        vec!["Topic context changed — review your understanding again."]
    );
    let serialized = serde_json::to_string(&view).unwrap();
    for value in [
        material.to_string(),
        "Pilot prep meeting memo".into(),
        "HIDDEN_REVISION_REASON".into(),
    ] {
        assert!(!serialized.contains(&value));
    }
    assert!(!spy.reads.lock().is_empty());
    assert!(spy
        .reads
        .lock()
        .iter()
        .all(|id| !protected_refs.contains(id)));
}

#[tokio::test]
async fn material_revision_leaves_the_same_members_other_topic_alignment_untouched() {
    let f = Fixture::new().await;
    let other = handle_open_topic(
        f.store.as_ref(),
        f.ids.as_ref(),
        &Clock,
        &principal(f.owner),
        OpenTopicRequest {
            command_id: f.ids.next_uuid(),
            title: "Other topic".into(),
            purpose: "Separate context".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    let mut request = f.request(UnderstandingActionWire::PoseKeyQuestion {
        question: "Other question".into(),
    });
    request.topic_id = other;
    f.retry(f.owner, request).await.unwrap();
    let other_version = f
        .service()
        .read(f.owner, other)
        .await
        .unwrap()
        .topic_version;
    let mut request = f.request(check(other_version, vec![], "Other alignment"));
    request.topic_id = other;
    f.retry(f.owner, request).await.unwrap();
    let before = f.service().read(f.owner, other).await.unwrap();
    let material = f.material().await;
    f.question(f.owner, "Affected topic question").await;
    f.execute(
        f.owner,
        check(f.version().await, vec![], "Affected alignment"),
    )
    .await
    .unwrap();
    f.revise(material, 1, "Only the first topic changed").await;
    assert_eq!(f.service().read(f.owner, other).await.unwrap(), before);
    assert!(before.my_checks[0].invalidation.is_none());
    assert!(before.my_checks[0].invalidation_reasons.is_empty());
    assert!(
        f.service().read(f.owner, f.topic).await.unwrap().my_checks[0]
            .invalidation
            .is_some()
    );
}

#[tokio::test]
async fn invalidation_reads_reauthorize_membership_and_topic_version_before_returning() {
    let f = Fixture::new().await;
    let material = f.material().await;
    f.question(f.owner, "A question").await;
    f.execute(
        f.member,
        check(f.version().await, vec![], "My understanding"),
    )
    .await
    .unwrap();
    f.revise(material, 1, "New evidence").await;
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    let service = TopicUnderstandingService::new(
        Arc::new(SnapshotReads(snapshot)),
        f.store.clone(),
        f.store.clone(),
        Arc::new(Clock),
        None,
    );
    f.revise(material, 2, "Even newer evidence").await;
    assert_eq!(
        service.read(f.member, f.topic).await,
        Err(WorkbenchError::Conflict)
    );
    f.membership(f.member, MembershipAction::Remove).await;
    assert_eq!(
        service.read(f.member, f.topic).await,
        Err(WorkbenchError::NotFound)
    );
}

#[tokio::test]
async fn reasons_follow_all_changes_in_order_and_deduplicate_reaction_causes() {
    let f = Fixture::new().await;
    let material = f.material().await;
    f.question(f.owner, "What changed?").await;
    f.execute(f.member, check(f.version().await, vec![], "Understood"))
        .await
        .unwrap();
    f.revise(material, 1, "First revision").await;
    f.revise(material, 2, "Second revision").await;
    let view = f.service().read(f.member, f.topic).await.unwrap();
    assert_eq!(view.my_checks[0].invalidation_reasons, vec![
        format!("No longer current: “Pilot prep meeting memo” changed from v1 to v2 at Topic v{}. Reason: First revision.", view.topic_version - 1),
        format!("No longer current: “Pilot prep meeting memo” changed from v2 to v3 at Topic v{}. Reason: Second revision.", view.topic_version),
    ]);
    assert_eq!(view.my_checks[0].invalidation.as_ref().unwrap().version, 2);
}

#[tokio::test]
async fn causeless_legacy_reactions_keep_the_original_material_details_without_new_reasons() {
    let f = Fixture::new().await;
    let material = f.material().await;
    f.question(f.owner, "Legacy question").await;
    f.execute(f.member, check(f.version().await, vec![], "Legacy check"))
        .await
        .unwrap();
    f.revise(material, 1, "Legacy source reason").await;
    let mut snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    for record in &mut snapshot.events {
        match &mut record.event {
            DomainEvent::TopicContextAdvanced(event) => event.cause = None,
            DomainEvent::AlignmentInvalidated(event) => event.cause = None,
            _ => {}
        }
    }
    let view = TopicUnderstandingService::new(
        Arc::new(SnapshotReads(snapshot)),
        f.store.clone(),
        f.store.clone(),
        Arc::new(Clock),
        None,
    )
    .read(f.member, f.topic)
    .await
    .unwrap();
    let check = &view.my_checks[0];
    assert!(check.invalidation_reasons.is_empty());
    assert!(!check.context_changed);
    let invalidation = check.invalidation.as_ref().unwrap();
    assert_eq!(invalidation.material_title, "Pilot prep meeting memo");
    assert_eq!(invalidation.previous_version, 1);
    assert_eq!(invalidation.version, 2);
    assert_eq!(invalidation.reason, "Legacy source reason");
    assert!(invalidation.cause.is_none());
}

#[tokio::test]
async fn unverifiable_material_sources_fall_back_without_exposing_material_metadata() {
    let f = Fixture::new().await;
    let material = f.material().await;
    f.question(f.owner, "Question").await;
    f.execute(f.member, check(f.version().await, vec![], "Check"))
        .await
        .unwrap();
    f.revise(material, 1, "Source reason").await;
    let snapshot = f.store.workbench_snapshot(f.topic).await.unwrap().unwrap();
    for mismatch in 0..5 {
        let mut invalid = snapshot.clone();
        for record in &mut invalid.events {
            if let DomainEvent::MaterialRevised(event) = &mut record.event {
                match mismatch {
                    0 => record.header.event_id = Uuid::from_u128(900),
                    1 => record.header.stream_id = Uuid::from_u128(901),
                    2 => event.topic_id = Uuid::from_u128(902),
                    3 => event.material_id = Uuid::from_u128(903),
                    _ => {}
                }
            }
            if mismatch == 4 {
                let cause = match &mut record.event {
                    DomainEvent::TopicContextAdvanced(event) => event.cause.as_mut(),
                    DomainEvent::AlignmentInvalidated(event) => event.cause.as_mut(),
                    _ => None,
                };
                if let Some(cause) = cause {
                    cause.kind = ChangeCauseKind::MaterialWithdrawn;
                }
            }
        }
        let view = TopicUnderstandingService::new(
            Arc::new(SnapshotReads(invalid)),
            f.store.clone(),
            f.store.clone(),
            Arc::new(Clock),
            None,
        )
        .read(f.member, f.topic)
        .await
        .unwrap();
        assert!(
            view.my_checks[0].invalidation.is_none(),
            "mismatch {mismatch}"
        );
        assert_eq!(
            view.my_checks[0].invalidation_reasons,
            vec!["Topic context changed — review your understanding again."],
            "mismatch {mismatch}"
        );
        let json = serde_json::to_string(&view).unwrap();
        assert!(!json.contains("Pilot prep meeting memo"));
        assert!(!json.contains(&material.to_string()));
    }
}
