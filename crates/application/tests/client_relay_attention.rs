// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client relay attention is derived from one authorized snapshot, never silence,
//! elapsed time, a read mark, or a client's supposed agreement.
use async_trait::async_trait;
use ideapot_application::ports::topic::TopicListSnapshot;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
    inspection::contains_uuid,
};
use ideapot_application::*;
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    agreement::{AgreementActionWire, AgreementCommandWire},
    understanding::{
        KeyQuestionAnswerInputWire, UnderstandingActionWire, UnderstandingCommandWire,
    },
    AttentionCategoryWire as Category, AttentionImportanceWire as Importance, AttentionItemWire,
    AttentionLinkWire, AttentionListWire, AttentionScreenWire as Screen, ClientRelaySummaryWire,
    NotificationDeliveryWire as Delivery,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::{
        atomic::{AtomicU64, AtomicUsize, Ordering},
        Arc,
    },
};

const O: u128 = 1;
const R: u128 = 2;
const C: u128 = 3;
const MEMBERS: [u128; 3] = [O, R, C];
const NOW: i64 = 1_700_000_000_000;
const DAY: i64 = 86_400_000;
const TODAY: i64 = 1_699_920_000_000_000;
const QUESTION: &str = "SECRET client question";
const QUOTE: &str = "SECRET client words";
const REASON: &str = "SECRET correction or silence reason";
const CONDITIONS: &str = "SECRET client conditions";
const WORDING: &str = "SECRET decision wording";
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
fn name(n: u128) -> &'static str {
    match n {
        O => "owner",
        R => "related",
        C => "recorder",
        _ => "outsider",
    }
}
fn normalized(mut summary: ClientRelaySummaryWire) -> ClientRelaySummaryWire {
    summary.read_at_micros = 0;
    summary
}
fn keys(list: &AttentionListWire) -> BTreeSet<String> {
    list.items
        .iter()
        .map(|item| item.item_key.clone())
        .collect()
}
fn relay_items(list: &AttentionListWire) -> Vec<AttentionItemWire> {
    list.items
        .iter()
        .filter(|item| {
            item.links
                .iter()
                .any(|link| link.screen == Screen::ClientRelay)
        })
        .cloned()
        .collect()
}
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
fn relay_link(label: &str, anchor: &str) -> AttentionLinkWire {
    AttentionLinkWire {
        label: label.into(),
        anchor: anchor.into(),
        screen: Screen::ClientRelay,
    }
}
fn impact_link(t: u64) -> AttentionLinkWire {
    AttentionLinkWire {
        label: "Review the impact".into(),
        anchor: format!("impact-change-v{t}"),
        screen: Screen::Impact,
    }
}
fn assert_item(item: &AttentionItemWire, expected_key: String, since: i64) {
    assert_eq!(item.item_key, expected_key);
    assert_eq!(item.category, Category::ChangesAffectingMe);
    assert_eq!(item.importance, Importance::Normal);
    assert_eq!(item.since_micros, since);
    assert!(item.premise.is_none());
    assert!(item.conditions.is_none());
    assert!(!item.read);
    assert!(item.announce);
}
fn assert_private(list: &AttentionListWire) {
    let json = serde_json::to_string(list).unwrap();
    let json = list.items.iter().fold(json, |json, item| {
        json.replace(&item.topic_id.to_string(), "TOPIC")
    });
    assert!(!contains_uuid(&json), "{json}");
    for secret in [QUESTION, QUOTE, REASON, CONDITIONS, WORDING] {
        assert!(!json.contains(secret), "{secret}: {json}");
    }
}

struct Topics {
    store: Arc<MemoryCommitPort>,
    topics: Vec<Uuid>,
}
#[async_trait]
impl TopicListPort for Topics {
    async fn list_topics(&self, _viewer: Uuid) -> Result<TopicListSnapshot, PortError> {
        let mut topics = Vec::new();
        for topic in &self.topics {
            if let Some(access) = self.store.topic_access_snapshot(*topic).await? {
                topics.push((
                    TopicListItem {
                        topic_id: *topic,
                        title: "Pilot".into(),
                        cursor: String::new(),
                    },
                    access,
                ));
            }
        }
        Ok((topics, LedgerPosition(self.store.event_count() as u64)))
    }
}

/// The same counting-reader pattern as attention.rs: one full snapshot and
/// one final light access check. Optionally commit an unmarked relay fact
/// immediately after returning s0, without changing the topic version.
struct Reads {
    store: Arc<MemoryCommitPort>,
    snapshots: AtomicUsize,
    access: AtomicUsize,
    bodies: AtomicUsize,
    inject: std::sync::Mutex<Option<CommitBatch>>,
}
impl Reads {
    fn new(store: Arc<MemoryCommitPort>) -> Self {
        Self {
            store,
            snapshots: AtomicUsize::new(0),
            access: AtomicUsize::new(0),
            bodies: AtomicUsize::new(0),
            inject: std::sync::Mutex::new(None),
        }
    }
    fn counts(&self) -> (usize, usize, usize) {
        (
            self.snapshots.load(Ordering::SeqCst),
            self.access.load(Ordering::SeqCst),
            self.bodies.load(Ordering::SeqCst),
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
        let snapshot = self.store.workbench_snapshot(topic).await?;
        let inject = self.inject.lock().unwrap().take();
        if let Some(batch) = inject {
            self.store.commit(batch).await?;
        }
        Ok(snapshot)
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
#[async_trait]
impl ContentStorePort for Reads {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError> {
        self.bodies.fetch_add(1, Ordering::SeqCst);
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

struct World {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: Arc<FakeClock>,
    commands: AtomicU64,
    topic: Uuid,
    key_question: Uuid,
}
impl World {
    async fn new() -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for member in MEMBERS {
            store.set_handle(id(member), name(member));
        }
        let mut world = Self {
            store,
            ids: FakeId::new(1_000_000, 1_000),
            clock: Arc::new(FakeClock::new(NOW)),
            commands: AtomicU64::new(0),
            topic: Uuid::nil(),
            key_question: Uuid::nil(),
        };
        world.topic = handle_open_topic(
            world.store.as_ref(),
            &world.ids,
            world.clock.as_ref(),
            &human(O),
            OpenTopicRequest {
                command_id: world.command(),
                title: "Pilot".into(),
                purpose: "Choose a pilot".into(),
            },
        )
        .await
        .unwrap()
        .topic_id;
        for member in [R, C] {
            world.member(member, MembershipAction::Admit).await;
        }
        for member in [O, R] {
            world
                .member(
                    member,
                    MembershipAction::Relate {
                        reason: "Takes part".into(),
                    },
                )
                .await;
        }
        world.key_question = world
            .understand(
                O,
                UnderstandingActionWire::PoseKeyQuestion {
                    question: "What should the pilot establish?".into(),
                },
            )
            .await;
        world
            .agreement(
                O,
                AgreementActionWire::ProposeDecision {
                    topic_version: world.version().await,
                    wording: WORDING.into(),
                    conditions: String::new(),
                    uncertainty: String::new(),
                    premises: Vec::new(),
                },
            )
            .await;
        for member in [O, R] {
            world.align(member).await;
            world.state(member).await;
        }
        world
    }
    fn command(&self) -> Uuid {
        id(0x6A90_0000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }
    fn ports(&self) -> TopicCommandPorts<'_> {
        TopicCommandPorts {
            commit: self.store.as_ref(),
            reads: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }
    fn personal(&self) -> AttentionCommandPorts<'_> {
        AttentionCommandPorts {
            commit: self.store.as_ref(),
            ledger: self.store.as_ref(),
            ids: &self.ids,
            clock: self.clock.as_ref(),
        }
    }
    fn reads(&self, reads: Arc<Reads>) -> AttentionReadPorts<'_> {
        AttentionReadPorts {
            topic_list: Arc::new(Topics {
                store: self.store.clone(),
                topics: vec![self.topic],
            }),
            access: reads.clone(),
            workbench: reads.clone(),
            sessions: Some(self.store.clone()),
            content: reads,
            ledger: self.store.as_ref(),
            clock: self.clock.clone(),
        }
    }
    async fn list_with(
        &self,
        viewer: u128,
        scope: Option<Uuid>,
        reads: Arc<Reads>,
    ) -> Result<AttentionListWire, AttentionError> {
        AttentionService {
            ports: self.reads(reads),
        }
        .read_reflected(&human(viewer), scope)
        .await
        .map(|read| read.0)
    }
    async fn list(&self, viewer: u128) -> AttentionListWire {
        self.list_with(
            viewer,
            Some(self.topic),
            Arc::new(Reads::new(self.store.clone())),
        )
        .await
        .unwrap()
    }
    fn summary_service(&self, reads: Arc<Reads>) -> ClientRelayService {
        ClientRelayService::new(reads.clone(), reads.clone(), reads, self.clock.clone())
    }
    async fn summary(&self, viewer: u128) -> ClientRelaySummaryWire {
        self.summary_service(Arc::new(Reads::new(self.store.clone())))
            .summary_reflected(id(viewer), self.topic)
            .await
            .unwrap()
            .0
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
    async fn member(&self, member: u128, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(O),
            MembershipRequest {
                command_id: self.command(),
                topic_id: self.topic,
                member_id: id(member),
                action,
            },
        )
        .await
        .unwrap();
    }
    /// The membership API has no separate unrelate event: readmission after
    /// removal restores membership but deliberately not relatedness.
    async fn unrelate(&self, member: u128) {
        self.member(member, MembershipAction::Remove).await;
        self.member(member, MembershipAction::Admit).await;
    }
    async fn understand(&self, member: u128, action: UnderstandingActionWire) -> Uuid {
        handle_understanding(
            self.store.as_ref(),
            UnderstandingReads {
                reads: self.store.clone(),
                access: self.store.clone(),
                sessions: None,
            },
            &self.ids,
            self.clock.as_ref(),
            &human(member),
            UnderstandingCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .unwrap()
        .target_id
    }
    async fn align(&self, member: u128) {
        self.understand(
            member,
            UnderstandingActionWire::RecordAlignment {
                topic_version: self.version().await,
                answers: vec![KeyQuestionAnswerInputWire {
                    question_id: self.key_question,
                    answer: "Pilot answer".into(),
                    meaning_unclear: false,
                }],
                reason: "Understand".into(),
                personal: None,
            },
        )
        .await;
    }
    async fn agreement(&self, member: u128, action: AgreementActionWire) {
        handle_agreement(
            self.store.as_ref(),
            self.store.clone(),
            self.store.clone(),
            &self.ids,
            self.clock.as_ref(),
            &human(member),
            AgreementCommandWire {
                command_id: self.command(),
                topic_id: self.topic,
                action,
            },
        )
        .await
        .unwrap();
    }
    async fn state(&self, member: u128) {
        self.agreement(
            member,
            AgreementActionWire::RecordDecisionStatement {
                topic_version: self.version().await,
                wording_version: 1,
                position: "Agree".into(),
                reason: "Agree".into(),
                audience: "RelatedMembers".into(),
            },
        )
        .await;
    }
    async fn pose(&self, member: u128) -> u64 {
        pose_client_question(
            &self.ports(),
            &human(member),
            PoseClientQuestionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                question: QUESTION.into(),
            },
        )
        .await
        .unwrap()
        .question
    }
    async fn answer(&self, member: u128, question: u64, marked: bool) {
        record_client_answer(
            &self.ports(),
            &human(member),
            RecordClientAnswerRequest {
                topic_id: self.topic,
                command_id: self.command(),
                question,
                quote: QUOTE.into(),
                speaker: "SECRET speaker".into(),
                channel: ClientChannel::Email,
                source_time_micros: TODAY,
                changes: if marked {
                    vec![ClientContextMark::Decision { version: 1 }]
                } else {
                    Vec::new()
                },
            },
        )
        .await
        .unwrap();
    }
    async fn opinion(&self) {
        record_client_opinion(
            &self.ports(),
            &human(C),
            RecordClientOpinionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                quote: QUOTE.into(),
                speaker: "SECRET speaker".into(),
                channel: ClientChannel::Meeting,
                source_time_micros: TODAY,
                changes: vec![ClientContextMark::Decision { version: 1 }],
            },
        )
        .await
        .unwrap();
    }
    async fn correct(&self, statement: u64, version: u64) {
        correct_client_statement(
            &self.ports(),
            &human(C),
            CorrectClientStatementRequest {
                topic_id: self.topic,
                command_id: self.command(),
                statement,
                version,
                quote: format!("{QUOTE} corrected {version}"),
                speaker: "SECRET speaker".into(),
                channel: ClientChannel::Email,
                source_time_micros: TODAY,
                reason: REASON.into(),
            },
        )
        .await
        .unwrap();
    }
    async fn supersede(&self, member: u128, supersedes: u64, marked: bool) {
        supersede_client_statement(
            &self.ports(),
            &human(member),
            SupersedeClientStatementRequest {
                topic_id: self.topic,
                command_id: self.command(),
                supersedes,
                quote: format!("{QUOTE} later"),
                speaker: "SECRET speaker".into(),
                channel: ClientChannel::Email,
                source_time_micros: TODAY,
                changes: if marked {
                    vec![ClientContextMark::Decision { version: 1 }]
                } else {
                    Vec::new()
                },
            },
        )
        .await
        .unwrap();
    }
    async fn officialize(&self) -> u64 {
        for member in [O, R] {
            self.align(member).await;
            self.state(member).await;
        }
        officialize_decision(
            &self.ports(),
            &human(O),
            OfficializeDecisionRequest {
                topic_id: self.topic,
                command_id: self.command(),
                topic_version: self.version().await,
                wording_version: 1,
            },
        )
        .await
        .unwrap()
        .official_version
    }
    async fn relay_result(&self, version: u64) {
        record_result_review_relay(
            &self.ports(),
            &human(C),
            RecordResultReviewRelayRequest {
                topic_id: self.topic,
                command_id: self.command(),
                official_version: version,
                standing: RelayedOfficialStanding::Current,
                channel: ClientChannel::Email,
                relayed_on_micros: TODAY,
            },
        )
        .await
        .unwrap();
    }
    fn review_request(&self, outcome: ClientReviewOutcomeKind) -> RecordClientReviewRequest {
        RecordClientReviewRequest {
            topic_id: self.topic,
            command_id: self.command(),
            result_relay: 1,
            outcome,
            conditions: (outcome == ClientReviewOutcomeKind::ConditionallyAccepted)
                .then(|| CONDITIONS.into()),
            quote: QUOTE.into(),
            speaker: "SECRET speaker".into(),
            channel: ClientChannel::Email,
            source_time_micros: TODAY,
            evidence: None,
            replaces: None,
            changes: Vec::new(),
        }
    }
    async fn review(&self, member: u128, request: RecordClientReviewRequest) {
        record_client_review(&self.ports(), &human(member), request)
            .await
            .unwrap();
    }
    async fn mark(&self, member: u128, keys: Vec<String>) -> Result<(), AttentionError> {
        mark_attention_read(
            self.personal(),
            self.reads(Arc::new(Reads::new(self.store.clone()))),
            &human(member),
            Some(self.topic),
            keys,
            self.command(),
        )
        .await
    }
    fn last_relay_event(&self) -> RecordedDomainEvent {
        self.store
            .events()
            .into_iter()
            .rev()
            .find(|record| matches!(record.event, DomainEvent::ClientRelay(_)))
            .unwrap()
    }
    async fn confirm(&self, member: u128) {
        confirm_no_change_needed(
            &self.ports(),
            &human(member),
            ConfirmNoChangeRequest {
                topic_id: self.topic,
                command_id: self.command(),
                reconsideration: 1,
                topic_version: self.version().await,
                reason: "The decision still holds".into(),
            },
        )
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn marked_answer_has_exact_keys_sentences_links_and_recipients_and_each_action_resolves_only_its_viewer(
) {
    let w = World::new().await;
    assert_eq!(w.pose(O).await, 1);
    let question = w.last_relay_event();
    w.answer(C, 1, true).await;
    let source = w.last_relay_event();
    let DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(recorded)) =
        &source.event
    else {
        panic!("answer")
    };
    let t = w.version().await;
    let k1 = key(
        "client_statement_changed_context",
        w.topic,
        recorded.statement_id,
        source.header.event_id,
    );
    let k3 = key(
        "client_answer_to_your_question",
        w.topic,
        question.header.event_id,
        source.header.event_id,
    );
    for viewer in [O, R] {
        let list = w.list(viewer).await;
        let items = relay_items(&list);
        assert_eq!(items.len(), if viewer == O { 2 } else { 1 });
        let changed = items.iter().find(|item| item.item_key == k1).unwrap();
        assert_item(changed, k1.clone(), source.header.recorded_at);
        assert_eq!(changed.reason, format!("Client statement 1 recorded by recorder changed the existing context at Topic v{t}."));
        assert_eq!(changed.impact, format!("You are a related member. Understanding checks and decision statements from before Topic v{t} are no longer current."));
        assert_eq!(changed.action, format!("Read what the client said, then check your understanding or state your position again at Topic v{t}."));
        assert_eq!(
            changed.links,
            vec![
                relay_link("Open the client statement", "client-statement-1"),
                impact_link(t)
            ]
        );
        if viewer == O {
            let answer = items.iter().find(|item| item.item_key == k3).unwrap();
            assert_item(answer, k3.clone(), source.header.recorded_at);
            assert_eq!(
                answer.reason,
                "recorder recorded the client's answer to your question 1 as client statement 1."
            );
            assert_eq!(answer.impact, "It is the client's answer in their own words, recorded by the team; it is not a team interpretation or the team's agreement.");
            assert_eq!(answer.action, "Read the client's answer.");
            assert_eq!(
                answer.links,
                vec![relay_link("Open the client's answer", "client-statement-1")]
            );
        }
        assert_private(&AttentionListWire { items, ..list });
    }
    assert!(relay_items(&w.list(C).await).is_empty());
    w.align(R).await;
    assert!(relay_items(&w.list(R).await).is_empty());
    assert_eq!(relay_items(&w.list(O).await).len(), 2);
    w.mark(O, vec![k1.clone(), k3.clone()]).await.unwrap();
    assert!(relay_items(&w.list(O).await).iter().all(|item| item.read));
    w.agreement(
        O,
        AgreementActionWire::RecordDecisionStatement {
            topic_version: w.version().await,
            wording_version: 1,
            position: "Hold".into(),
            reason: "Reviewing the client's change".into(),
            audience: "RelatedMembers".into(),
        },
    )
    .await;
    let remaining = relay_items(&w.list(O).await);
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].item_key, k3);
    assert!(remaining[0].read);
    assert_eq!(w.mark(O, vec![k1]).await, Err(AttentionError::NotFound));
}

#[tokio::test]
async fn unmarked_answers_self_authorship_and_unrelated_question_authors_follow_k3_only() {
    let w = World::new().await;
    w.pose(O).await;
    w.answer(C, 1, false).await;
    assert_eq!(relay_items(&w.list(O).await).len(), 1);
    assert!(relay_items(&w.list(R).await).is_empty());
    assert!(relay_items(&w.list(C).await).is_empty());
    w.pose(C).await;
    w.answer(O, 2, false).await;
    let items = relay_items(&w.list(C).await);
    assert_eq!(items.len(), 1);
    assert_eq!(
        items[0].reason,
        "owner recorded the client's answer to your question 2 as client statement 2."
    );
    w.pose(R).await;
    w.answer(R, 3, false).await;
    assert!(relay_items(&w.list(R).await).is_empty());
    let before = items[0].item_key.clone();
    w.member(C, MembershipAction::Remove).await;
    assert_eq!(
        w.list_with(C, Some(w.topic), Arc::new(Reads::new(w.store.clone())))
            .await,
        Err(AttentionError::NotFound)
    );
    assert_eq!(w.mark(C, vec![before]).await, Err(AttentionError::NotFound));
}

#[tokio::test]
async fn corrections_and_supersession_replace_keys_not_read_marks_or_statement_counts() {
    let w = World::new().await;
    w.pose(O).await;
    let question = w.last_relay_event();
    w.answer(C, 1, true).await;
    let old: Vec<_> = relay_items(&w.list(O).await)
        .iter()
        .map(|item| item.item_key.clone())
        .collect();
    w.mark(O, old.clone()).await.unwrap();
    w.correct(1, 1).await;
    let correction = w.last_relay_event();
    let t = w.version().await;
    let DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementCorrected(corrected)) =
        &correction.event
    else {
        panic!("correction")
    };
    let items = relay_items(&w.list(O).await);
    assert_eq!(items.len(), 2);
    let k1 = key(
        "client_statement_changed_context",
        w.topic,
        corrected.statement_id,
        correction.header.event_id,
    );
    let k3 = key(
        "client_answer_to_your_question",
        w.topic,
        question.header.event_id,
        correction.header.event_id,
    );
    let changed = items.iter().find(|item| item.item_key == k1).unwrap();
    assert_item(changed, k1.clone(), correction.header.recorded_at);
    assert_eq!(changed.reason, format!("Client statement 1 corrected by recorder to wording v2 changed the existing context at Topic v{t}."));
    let answer = items.iter().find(|item| item.item_key == k3).unwrap();
    assert_item(answer, k3, correction.header.recorded_at);
    assert_eq!(answer.reason, "recorder corrected the record of the client's answer to your question 1 (client statement 1, wording v2).");
    for stale in old {
        assert_eq!(w.mark(O, vec![stale]).await, Err(AttentionError::NotFound));
    }
    assert_eq!(w.summary(O).await.statements, 1);
    w.correct(1, 2).await;
    let twice = relay_items(&w.list(O).await);
    assert_eq!(twice.len(), 2);
    assert!(twice
        .iter()
        .all(|item| !items.iter().any(|old| old.item_key == item.item_key)));
    w.supersede(R, 1, true).await;
    let source = w.last_relay_event();
    let t = w.version().await;
    let DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(recorded)) =
        &source.event
    else {
        panic!("supersession")
    };
    let items = relay_items(&w.list(O).await);
    assert_eq!(items.len(), 2);
    let changed = items
        .iter()
        .find(|item| {
            item.item_key
                == key(
                    "client_statement_changed_context",
                    w.topic,
                    recorded.statement_id,
                    source.header.event_id,
                )
        })
        .unwrap();
    assert_eq!(changed.reason, format!("Client statement 2 recorded by related, which supersedes client statement 1, changed the existing context at Topic v{t}."));
    assert_eq!(
        changed.links[0],
        relay_link("Open the client statement", "client-statement-2")
    );
    let answer = items
        .iter()
        .find(|item| {
            item.item_key
                == key(
                    "client_answer_to_your_question",
                    w.topic,
                    question.header.event_id,
                    source.header.event_id,
                )
        })
        .unwrap();
    assert_eq!(answer.reason, "related recorded what the client said later in answer to your question 1 as client statement 2; it supersedes client statement 1.");
    assert!(relay_items(&w.list(R).await).is_empty());
    assert!(relay_items(&w.list(C).await).is_empty());
    assert_eq!(w.summary(O).await.statements, 1);
    assert_eq!(w.mark(O, vec![k1]).await, Err(AttentionError::NotFound));
}

#[tokio::test]
async fn marked_opinion_has_no_question_item_and_current_relatedness_and_former_names_are_respected(
) {
    let w = World::new().await;
    w.opinion().await;
    for viewer in [O, R] {
        assert_eq!(relay_items(&w.list(viewer).await).len(), 1);
    }
    w.unrelate(R).await;
    assert!(relay_items(&w.list(R).await).is_empty());
    w.member(C, MembershipAction::Remove).await;
    let items = relay_items(&w.list(O).await);
    assert_eq!(items.len(), 1);
    assert!(items[0].reason.contains("recorded by a former member"));
    assert_private(&w.list(O).await);
}

#[tokio::test]
async fn all_review_outcomes_have_exact_sentences_and_only_current_related_nonrecorders_receive_them(
) {
    for (outcome, reason, impact) in [
        (ClientReviewOutcomeKind::Accepted, "accepted official version 1", "The client's acceptance is recorded only for official version 1. It does not change the team's agreement or the official content."),
        (ClientReviewOutcomeKind::ConditionallyAccepted, "accepted official version 1 with conditions", "The client's acceptance is recorded only for official version 1. It does not change the team's agreement or the official content. The client's conditions are in the client relay."),
        (ClientReviewOutcomeKind::NotAccepted, "did not accept official version 1", "It is not marked as changing the existing context, so the topic, its agreement and its official content are unchanged."),
        (ClientReviewOutcomeKind::ChangeRequested, "requested changes to official version 1", "It is not marked as changing the existing context, so the topic, its agreement and its official content are unchanged."),
    ] {
        let w = World::new().await; assert_eq!(w.officialize().await, 1); w.relay_result(1).await;
        let before = w.version().await;
        w.review(C, w.review_request(outcome)).await;
        assert_eq!(w.version().await, before);
        let source = w.last_relay_event();
        let DomainEvent::ClientRelay(ClientRelayEvent::ClientReviewRecorded(recorded)) = &source.event else { panic!("review") };
        let k2 = key("client_review_recorded", w.topic, recorded.review_id, source.header.event_id);
        for viewer in [O, R] {
            let list = w.list(viewer).await; let items = relay_items(&list); assert_eq!(items.len(), 1);
            assert_item(&items[0], k2.clone(), source.header.recorded_at);
            assert_eq!(items[0].reason, format!("recorder recorded that the client {reason} (client review response 1 to relay 1)."));
            assert_eq!(items[0].impact, impact); assert_eq!(items[0].action, "Read the client's response.");
            assert_eq!(items[0].links, vec![relay_link("Open the client response", "client-review-1")]);
            assert_private(&AttentionListWire { items, ..list });
        }
        assert!(relay_items(&w.list(C).await).is_empty());
        w.mark(O, vec![k2.clone()]).await.unwrap();
        w.align(O).await; w.state(O).await;
        assert!(relay_items(&w.list(O).await)[0].read, "an unmarked review remains after acting");
        w.unrelate(R).await;
        assert!(relay_items(&w.list(R).await).is_empty());
        w.assert_shared_official().await;
    }
}

impl World {
    async fn assert_shared_official(&self) {
        let summary = self.summary(O).await.official.unwrap();
        let official = OfficialContentService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(O), self.topic)
        .await
        .unwrap()
        .0;
        assert_eq!(summary.latest_client_relay, official.latest_client_relay);
        assert_eq!(summary.latest_client_review, official.latest_client_review);
        let relay = ClientRelayService::new(
            self.store.clone(),
            self.store.clone(),
            self.store.clone(),
            self.clock.clone(),
        )
        .read_reflected(id(O), self.topic)
        .await
        .unwrap()
        .0;
        assert_eq!(summary.latest_client_review, relay.latest_client_review);
    }
}

#[tokio::test]
async fn marked_review_replacement_reconfirmation_reofficialization_and_past_response_remove_old_keys(
) {
    let w = World::new().await;
    w.officialize().await;
    w.relay_result(1).await;
    w.review(C, w.review_request(ClientReviewOutcomeKind::Accepted))
        .await;
    let old = relay_items(&w.list(O).await)[0].item_key.clone();
    let request = RecordClientReviewRequest {
        replaces: Some(ClientReviewReplacesRequest::LaterResponse { review: 1 }),
        changes: vec![ClientContextMark::Decision { version: 1 }],
        ..w.review_request(ClientReviewOutcomeKind::ChangeRequested)
    };
    w.review(R, request).await;
    let t = w.version().await;
    let items = relay_items(&w.list(O).await);
    assert_eq!(items.len(), 1);
    let item = &items[0];
    assert_ne!(item.item_key, old);
    assert_eq!(item.reason, "related recorded that the client requested changes to official version 1 (client review response 2 to relay 1).");
    assert_eq!(item.impact, format!("It changed the existing context at Topic v{t}. Understanding checks and decision statements from before it are no longer current."));
    assert_eq!(item.action, format!("Read the client's response, then check your understanding or state your position again at Topic v{t}."));
    assert_eq!(
        item.links,
        vec![
            relay_link("Open the client response", "client-review-2"),
            impact_link(t)
        ]
    );
    assert_eq!(w.mark(O, vec![old]).await, Err(AttentionError::NotFound));
    w.mark(O, vec![item.item_key.clone()]).await.unwrap();
    assert!(relay_items(&w.list(R).await).is_empty());
    assert!(relay_items(&w.list(C).await).is_empty());
    w.confirm(O).await;
    assert!(relay_items(&w.list(O).await).is_empty());
    assert_eq!(
        w.mark(O, vec![item.item_key.clone()]).await,
        Err(AttentionError::NotFound)
    );
    assert_eq!(w.officialize().await, 2);
    w.review(
        C,
        RecordClientReviewRequest {
            replaces: Some(ClientReviewReplacesRequest::LaterResponse { review: 2 }),
            ..w.review_request(ClientReviewOutcomeKind::Accepted)
        },
    )
    .await;
    for viewer in MEMBERS {
        assert!(relay_items(&w.list(viewer).await).is_empty());
    }
    let summary = w.summary(O).await;
    assert_eq!(summary.official.as_ref().unwrap().official_version, 2);
    assert!(summary
        .official
        .as_ref()
        .unwrap()
        .latest_client_review
        .is_some());
    w.assert_shared_official().await;
}

#[tokio::test]
async fn no_change_confirmation_resolves_statement_context_and_a_new_official_version_resolves_unmarked_review(
) {
    let w = World::new().await;
    w.officialize().await;
    w.relay_result(1).await;
    w.review(C, w.review_request(ClientReviewOutcomeKind::Accepted))
        .await;
    w.opinion().await;
    assert_eq!(relay_items(&w.list(R).await).len(), 2);
    w.confirm(R).await;
    let items = relay_items(&w.list(R).await);
    assert_eq!(items.len(), 1);
    assert!(items[0].reason.contains("accepted official version"));
    assert_eq!(relay_items(&w.list(O).await).len(), 2);
    w.officialize().await;
    assert!(relay_items(&w.list(O).await).is_empty());
    assert!(relay_items(&w.list(R).await).is_empty());
}

#[tokio::test]
async fn silence_clock_summary_privacy_and_read_counts_are_invariant_for_all_current_members() {
    let w = World::new().await;
    let empty = w.summary(O).await;
    assert_eq!(
        (
            empty.questions,
            empty.unconfirmed_questions,
            empty.no_response_questions,
            empty.statements
        ),
        (0, 0, 0, 0)
    );
    assert!(empty.official.is_none());
    w.officialize().await;
    assert!(w
        .summary(O)
        .await
        .official
        .unwrap()
        .latest_client_relay
        .is_none());
    let mut baselines = BTreeMap::new();
    for viewer in MEMBERS {
        baselines.insert(viewer, keys(&w.list(viewer).await));
    }
    let reads = Arc::new(Reads::new(w.store.clone()));
    w.list_with(O, Some(w.topic), reads.clone()).await.unwrap();
    let baseline_counts = reads.counts();
    w.pose(O).await;
    w.pose(C).await;
    let assert_unchanged = || async {
        for viewer in MEMBERS {
            assert_eq!(keys(&w.list(viewer).await), baselines[&viewer]);
        }
    };
    assert_unchanged().await;
    record_client_question_relayed(
        &w.ports(),
        &human(C),
        RecordClientQuestionRelayedRequest {
            topic_id: w.topic,
            command_id: w.command(),
            question: 1,
            channel: ClientChannel::Email,
            relayed_on_micros: TODAY - 400 * DAY * 1_000,
        },
    )
    .await
    .unwrap();
    assert_unchanged().await;
    record_client_no_response(
        &w.ports(),
        &human(O),
        RecordClientNoResponseRequest {
            topic_id: w.topic,
            command_id: w.command(),
            question: 1,
            relay: 1,
            checked_on_micros: TODAY,
            reason: REASON.into(),
        },
    )
    .await
    .unwrap();
    assert_unchanged().await;
    w.relay_result(1).await;
    assert_unchanged().await;
    let reads = Arc::new(Reads::new(w.store.clone()));
    w.list_with(O, Some(w.topic), reads.clone()).await.unwrap();
    assert_eq!(reads.counts(), baseline_counts);
    let reads = Arc::new(Reads::new(w.store.clone()));
    let summary = w
        .summary_service(reads.clone())
        .summary_reflected(id(O), w.topic)
        .await
        .unwrap()
        .0;
    assert_eq!(reads.counts(), (1, 1, 0));
    assert_eq!(
        (
            summary.questions,
            summary.unconfirmed_questions,
            summary.no_response_questions,
            summary.statements
        ),
        (2, 2, 1, 0)
    );
    let json = serde_json::to_string(&normalized(summary.clone())).unwrap();
    assert!(!contains_uuid(&json));
    let field_names: BTreeMap<String, serde::de::IgnoredAny> = serde_json::from_str(&json).unwrap();
    assert_eq!(
        field_names.into_keys().collect::<Vec<_>>(),
        [
            "no_response_questions",
            "official",
            "questions",
            "read_at_micros",
            "schema_version",
            "statements",
            "topic_version",
            "unconfirmed_questions"
        ]
    );
    let mut lists = BTreeMap::new();
    for viewer in MEMBERS {
        assert_eq!(
            normalized(w.summary(viewer).await),
            normalized(summary.clone())
        );
        lists.insert(viewer, w.list(viewer).await);
    }
    w.assert_shared_official().await;
    w.clock.set_time(NOW + 400 * DAY);
    for viewer in MEMBERS {
        let list = w.list(viewer).await;
        assert_eq!(list.items, lists[&viewer].items);
        assert!(list.summaries.is_empty());
        assert_eq!(
            serde_json::to_string(&normalized(w.summary(viewer).await)).unwrap(),
            json
        );
    }
    let service = w.summary_service(Arc::new(Reads::new(w.store.clone())));
    assert_eq!(
        service.summary_reflected(id(99), w.topic).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        service.summary_reflected(id(O), id(999)).await,
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        w.list_with(99, Some(w.topic), Arc::new(Reads::new(w.store.clone())))
            .await,
        Err(AttentionError::NotFound)
    );
    assert_eq!(
        w.list_with(O, Some(id(999)), Arc::new(Reads::new(w.store.clone())))
            .await,
        Err(AttentionError::NotFound)
    );
}

#[tokio::test]
async fn daily_delivery_counts_each_relay_kind_in_yesterdays_window_and_never_announces() {
    let w = World::new().await;
    w.officialize().await;
    w.relay_result(1).await;
    set_notification_settings(
        w.personal(),
        &human(O),
        Delivery::Immediate,
        Delivery::DailySummary,
        w.command(),
    )
    .await
    .unwrap();
    w.pose(O).await;
    w.answer(C, 1, true).await;
    w.review(C, w.review_request(ClientReviewOutcomeKind::Accepted))
        .await;
    let today = w.list(O).await;
    assert_eq!(relay_items(&today).len(), 3);
    assert!(relay_items(&today).iter().all(|item| !item.announce));
    assert!(today.summaries.is_empty());
    let count = u32::try_from(
        today
            .items
            .iter()
            .filter(|item| item.category == Category::ChangesAffectingMe)
            .count(),
    )
    .unwrap();
    assert!(count >= 3);
    w.clock.set_time(NOW + DAY);
    let tomorrow = w.list(O).await;
    assert!(relay_items(&tomorrow).iter().all(|item| !item.announce));
    let summaries: Vec<_> = tomorrow
        .summaries
        .iter()
        .filter(|summary| summary.category == Category::ChangesAffectingMe)
        .collect();
    assert_eq!(summaries.len(), 1);
    assert_eq!(summaries[0].day, "2023-11-14");
    assert_eq!(summaries[0].count, count);
    w.mark(
        O,
        relay_items(&tomorrow)
            .iter()
            .map(|item| item.item_key.clone())
            .collect(),
    )
    .await
    .unwrap();
    assert!(relay_items(&w.list(O).await)
        .iter()
        .all(|item| item.read && !item.announce));
    assert!(relay_items(&w.list(R).await)
        .iter()
        .all(|item| !item.read && item.announce));
    let before = w.list(O).await;
    let summary_before = normalized(w.summary(O).await);
    w.clock.set_time(NOW + 400 * DAY);
    let future = w.list(O).await;
    assert!(future.summaries.is_empty());
    assert_eq!(future.items, before.items);
    assert_eq!(normalized(w.summary(O).await), summary_before);
}

#[tokio::test]
async fn another_topic_is_unchanged_and_unmarked_commit_between_s0_and_s2_is_not_partially_folded()
{
    let w = World::new().await;
    let other = handle_open_topic(
        w.store.as_ref(),
        &w.ids,
        w.clock.as_ref(),
        &human(O),
        OpenTopicRequest {
            command_id: w.command(),
            title: "Other topic".into(),
            purpose: "Separate".into(),
        },
    )
    .await
    .unwrap()
    .topic_id;
    let service = w.summary_service(Arc::new(Reads::new(w.store.clone())));
    let before = service.summary_reflected(id(O), other).await.unwrap().0;
    w.pose(O).await;
    let before_attention = w.list(O).await;
    let reader = Arc::new(Reads::new(w.store.clone()));
    let snapshot = w.snapshot().await;
    // Capture the real command's batch, then commit it after the read's s0.
    struct Capture(std::sync::Mutex<Option<CommitBatch>>, Arc<MemoryCommitPort>);
    #[async_trait]
    impl CommitPort for Capture {
        async fn acquire_command_guard(
            &self,
            key: &IdempotencyKey,
        ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
            self.1.acquire_command_guard(key).await
        }
        async fn verify_snapshot(
            &self,
            topic_guard: Option<&ideapot_application::TopicSnapshotGuard>,
            expected_versions: &[ideapot_application::ExpectedStreamVersion],
        ) -> Result<Box<dyn CommandExecutionGuard>, ideapot_application::ports::PortError> {
            self.1.verify_snapshot(topic_guard, expected_versions).await
        }

        async fn lookup_idempotent(
            &self,
            key: &IdempotencyKey,
            digest: [u8; 32],
        ) -> Result<Option<CommitReceipt>, PortError> {
            self.1.lookup_idempotent(key, digest).await
        }
        async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError> {
            *self.0.lock().unwrap() = Some(batch);
            Err(PortError::Unavailable("captured".into()))
        }
    }
    let capture = Capture(std::sync::Mutex::new(None), w.store.clone());
    let result = record_client_answer(
        &TopicCommandPorts {
            commit: &capture,
            ..w.ports()
        },
        &human(C),
        RecordClientAnswerRequest {
            topic_id: w.topic,
            command_id: w.command(),
            question: 1,
            quote: QUOTE.into(),
            speaker: "SECRET speaker".into(),
            channel: ClientChannel::Email,
            source_time_micros: TODAY,
            changes: Vec::new(),
        },
    )
    .await;
    assert!(result.is_err());
    *reader.inject.lock().unwrap() = capture.0.lock().unwrap().take();
    let read = w.list_with(O, Some(w.topic), reader).await.unwrap();
    assert_eq!(read.items, before_attention.items);
    assert_eq!(w.version().await, snapshot.access.facts.version);
    assert_eq!(
        relay_items(&w.list(O).await).len(),
        1,
        "the next live read sees the whole committed fact"
    );
    assert_eq!(
        normalized(service.summary_reflected(id(O), other).await.unwrap().0),
        normalized(before)
    );
    let other_list = w
        .list_with(O, Some(other), Arc::new(Reads::new(w.store.clone())))
        .await
        .unwrap();
    assert!(relay_items(&other_list).is_empty());
}

#[tokio::test]
async fn unmarked_latest_answer_correction_and_supersession_refresh_only_the_authors_key() {
    let w = World::new().await;
    w.pose(O).await;
    let question = w.last_relay_event();
    let version = w.version().await;
    w.answer(C, 1, false).await;
    let first = relay_items(&w.list(O).await);
    assert_eq!(first.len(), 1);
    w.mark(O, vec![first[0].item_key.clone()]).await.unwrap();
    w.correct(1, 1).await;
    let corrected = relay_items(&w.list(O).await);
    assert_eq!(corrected.len(), 1);
    assert_ne!(corrected[0].item_key, first[0].item_key);
    assert!(!corrected[0].read);
    assert_eq!(w.version().await, version);
    w.answer(C, 1, false).await;
    let latest = w.last_relay_event();
    let items = relay_items(&w.list(O).await);
    assert_eq!(
        items.len(),
        1,
        "the highest answer number wins even without supersession"
    );
    assert_eq!(
        items[0].item_key,
        key(
            "client_answer_to_your_question",
            w.topic,
            question.header.event_id,
            latest.header.event_id
        )
    );
    assert_eq!(
        items[0].reason,
        "recorder recorded the client's answer to your question 1 as client statement 2."
    );
    w.supersede(R, 2, false).await;
    let source = w.last_relay_event();
    let items = relay_items(&w.list(O).await);
    assert_eq!(items.len(), 1);
    assert_item(
        &items[0],
        key(
            "client_answer_to_your_question",
            w.topic,
            question.header.event_id,
            source.header.event_id,
        ),
        source.header.recorded_at,
    );
    assert_eq!(items[0].reason, "related recorded what the client said later in answer to your question 1 as client statement 3; it supersedes client statement 2.");
    assert_eq!(w.version().await, version);
    assert_eq!(w.summary(O).await.statements, 2);
    for viewer in [R, C] {
        assert!(relay_items(&w.list(viewer).await).is_empty());
    }
}

#[tokio::test]
async fn current_version_review_uses_client_date_then_review_number_across_relays() {
    let w = World::new().await;
    w.officialize().await;
    w.relay_result(1).await;
    w.clock.set_time(NOW + 2 * DAY);
    w.review(
        C,
        RecordClientReviewRequest {
            source_time_micros: TODAY + DAY * 1_000,
            ..w.review_request(ClientReviewOutcomeKind::Accepted)
        },
    )
    .await;
    let first = relay_items(&w.list(O).await)[0].clone();
    w.relay_result(1).await;
    w.review(
        C,
        RecordClientReviewRequest {
            result_relay: 2,
            ..w.review_request(ClientReviewOutcomeKind::NotAccepted)
        },
    )
    .await;
    assert_eq!(
        relay_items(&w.list(O).await),
        vec![first.clone()],
        "a later recording of an earlier response is not the version's latest response"
    );
    w.review(
        C,
        RecordClientReviewRequest {
            result_relay: 2,
            source_time_micros: TODAY + DAY * 1_000,
            replaces: Some(ClientReviewReplacesRequest::LaterResponse { review: 2 }),
            ..w.review_request(ClientReviewOutcomeKind::ChangeRequested)
        },
    )
    .await;
    let source = w.last_relay_event();
    let DomainEvent::ClientRelay(ClientRelayEvent::ClientReviewRecorded(recorded)) = &source.event
    else {
        panic!("review")
    };
    let items = relay_items(&w.list(O).await);
    assert_eq!(items.len(), 1);
    assert_item(
        &items[0],
        key(
            "client_review_recorded",
            w.topic,
            recorded.review_id,
            source.header.event_id,
        ),
        source.header.recorded_at,
    );
    assert_eq!(items[0].reason, "recorder recorded that the client requested changes to official version 1 (client review response 3 to relay 2).");
    assert_eq!(
        w.mark(O, vec![first.item_key]).await,
        Err(AttentionError::NotFound)
    );
    w.member(C, MembershipAction::Remove).await;
    assert!(relay_items(&w.list(O).await)[0]
        .reason
        .starts_with("a former member recorded"));
    w.assert_shared_official().await;
}

#[tokio::test]
async fn populated_relay_summary_reads_no_bodies_and_attention_adds_no_reads() {
    let w = World::new().await;
    w.officialize().await;
    let baseline = Arc::new(Reads::new(w.store.clone()));
    w.list_with(O, Some(w.topic), baseline.clone())
        .await
        .unwrap();
    w.relay_result(1).await;
    w.pose(O).await;
    w.answer(C, 1, true).await;
    w.review(
        C,
        w.review_request(ClientReviewOutcomeKind::ConditionallyAccepted),
    )
    .await;
    let populated = Arc::new(Reads::new(w.store.clone()));
    let list = w
        .list_with(O, Some(w.topic), populated.clone())
        .await
        .unwrap();
    assert_eq!(relay_items(&list).len(), 3);
    assert_eq!(populated.counts(), baseline.counts());
    let reads = Arc::new(Reads::new(w.store.clone()));
    let summary = w
        .summary_service(reads.clone())
        .summary_reflected(id(O), w.topic)
        .await
        .unwrap()
        .0;
    assert_eq!(reads.counts(), (1, 1, 0));
    assert_eq!(
        (
            summary.questions,
            summary.unconfirmed_questions,
            summary.statements
        ),
        (1, 0, 1)
    );
    let expected = serde_json::to_string(&normalized(summary.clone())).unwrap();
    for viewer in MEMBERS {
        assert_eq!(
            serde_json::to_string(&normalized(w.summary(viewer).await)).unwrap(),
            expected
        );
    }
    assert!(!contains_uuid(&expected));
    for secret in [QUOTE, QUESTION, CONDITIONS, REASON, WORDING] {
        assert!(!expected.contains(secret));
    }
    w.assert_shared_official().await;
    w.member(R, MembershipAction::Remove).await;
    assert_eq!(
        w.summary_service(Arc::new(Reads::new(w.store.clone())))
            .summary_reflected(id(R), w.topic)
            .await,
        Err(WorkbenchError::NotFound)
    );
}
