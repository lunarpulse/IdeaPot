// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Recipient candidates and delivery of expert clarification requests against
//! the in-memory ledger: recipient-only reads, revocation, and the second
//! snapshot taken after the narrow port read.
use std::sync::{
    atomic::{AtomicU64, Ordering},
    Arc,
};

use async_trait::async_trait;
use ideapot_application::testkit::{
    commit_memory::MemoryCommitPort,
    determinism_fakes::{FakeClock, FakeId},
};
use ideapot_application::{
    approve_data_processing, ask_question, dispatch_expert_request, expert_requests,
    handle_membership, handle_open_topic, open_ai_session, raise_question_limit,
    request_expert_clarification, resume_ai_session, AccessReadPort, AddressedExpertRequests,
    AiSessionCommandError as Error, AiSessionReadPort, AiSessionState, ApproveDataProcessing,
    ExpertRequestDelivery, ExpertRequestStatus as Status, ExpertRequestSummary, LedgerPosition,
    MembershipAction, MembershipRequest, ModelAnswer, ModelError, ModelPort, ModelRequest,
    OpenTopicRequest, PartialPerspective, PortError, Principal, TopicAccessSnapshot,
    TopicAiContext,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use parking_lot::Mutex;

struct Model;
#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, _request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        Ok(ModelAnswer {
            evidence: vec!["evidence".into()],
            hypotheses: vec![],
            unknowns: vec![],
            inaccessible_evidence_count: 0,
            partial_perspective: PartialPerspective::default(),
            follow_up: None,
            stale: Vec::new(),
        })
    }
}

fn human(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

const OWNER: u128 = 1;
const EXPERT: u128 = 2;
const COLLEAGUE: u128 = 3;
const BYSTANDER: u128 = 4;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

struct World {
    store: Arc<MemoryCommitPort>,
    ids: FakeId,
    clock: FakeClock,
    topic: Uuid,
    session: Uuid,
    turn: Uuid,
    commands: AtomicU64,
}

impl World {
    fn command(&self) -> Uuid {
        Uuid::from_u128(0x9000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)))
    }

    async fn member(&self, topic: Uuid, member: Uuid, action: MembershipAction) {
        handle_membership(
            self.store.as_ref(),
            self.store.clone(),
            &self.ids,
            &self.clock,
            &human(id(OWNER)),
            MembershipRequest {
                command_id: self.command(),
                topic_id: topic,
                member_id: member,
                action,
            },
        )
        .await
        .expect("membership");
    }

    async fn relate(&self, topic: Uuid, member: Uuid, reason: &str) {
        self.member(
            topic,
            member,
            MembershipAction::Relate {
                reason: reason.into(),
            },
        )
        .await;
    }

    async fn open_topic(&self, title: &str) -> Uuid {
        handle_open_topic(
            self.store.as_ref(),
            &self.ids,
            &self.clock,
            &human(id(OWNER)),
            OpenTopicRequest {
                command_id: self.command(),
                title: title.into(),
                purpose: "purpose".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id
    }

    /// Owner `owner`, related experts `zed` and `alpha`, an unrelated member,
    /// and a private session with `limit` questions that answered one.
    async fn new(limit: u32) -> Self {
        let store = Arc::new(MemoryCommitPort::default());
        for (member, handle) in [
            (OWNER, "owner"),
            (EXPERT, "zed"),
            (COLLEAGUE, "alpha"),
            (BYSTANDER, "bystander"),
        ] {
            store.set_handle(id(member), handle);
        }
        let world = World {
            store,
            ids: FakeId::new(1000, 1000),
            clock: FakeClock::new(1_000),
            topic: Uuid::nil(),
            session: Uuid::nil(),
            turn: Uuid::nil(),
            commands: 0.into(),
        };
        let topic = world.open_topic("Pilot topic").await;
        for member in [EXPERT, COLLEAGUE, BYSTANDER] {
            world
                .member(topic, id(member), MembershipAction::Admit)
                .await;
        }
        world.relate(topic, id(EXPERT), "Reviews the pilot").await;
        world.relate(topic, id(COLLEAGUE), "Ran the survey").await;
        world.relate(topic, id(OWNER), "Asked the question").await;
        approve_data_processing(
            world.store.as_ref(),
            &world.ids,
            &world.clock,
            &human(id(OWNER)),
            ApproveDataProcessing {
                provider: "openai".into(),
                model_id: "gpt-6-luna".into(),
                purpose: "demo".into(),
                store_responses: false,
                hosted_tools: vec![],
                approver_id: id(OWNER),
                approved_topic_ids: vec![topic],
            },
            world.command(),
        )
        .await
        .expect("approval");
        let opened = open_ai_session(
            world.store.as_ref(),
            world.store.as_ref(),
            &world.ids,
            &world.clock,
            &human(id(OWNER)),
            topic,
            Some(limit),
        )
        .await
        .expect("session");
        let mut world = World {
            topic,
            session: opened.session_id,
            ..world
        };
        world.ask("first question").await.expect("first answer");
        let view = world
            .store
            .session_content(world.session)
            .await
            .unwrap()
            .unwrap();
        world.turn = view.turns[0].event_id;
        world
    }

    async fn ask(&self, question: &str) -> Result<(), Error> {
        ask_question(
            self.store.as_ref(),
            self.store.as_ref(),
            self.store.as_ref(),
            self.store.as_ref(),
            &Model,
            &self.ids,
            &self.clock,
            &human(id(OWNER)),
            self.session,
            self.command(),
            question.into(),
            None,
            None,
            "gpt-6-luna",
            Some(12000),
        )
        .await
        .map(|_| ())
    }

    async fn request_to(&self, recipient: u128, question: &str) -> ExpertRequestSummary {
        request_expert_clarification(
            self.store.as_ref(),
            self.store.as_ref(),
            &self.ids,
            &self.clock,
            &human(id(OWNER)),
            self.session,
            self.command(),
            id(recipient),
            self.turn,
            question.into(),
            format!("why {question}"),
        )
        .await
        .expect("request recorded")
    }

    async fn dispatch(&self, request: Uuid) -> ExpertRequestSummary {
        dispatch_expert_request(
            self.store.as_ref(),
            self.store.as_ref(),
            &self.ids,
            &self.clock,
            &human(id(OWNER)),
            self.session,
            self.command(),
            request,
        )
        .await
        .expect("dispatched")
    }

    async fn sent(&self) -> Vec<ExpertRequestSummary> {
        expert_requests(self.store.as_ref(), &human(id(OWNER)), self.session)
            .await
            .expect("owner list")
    }

    fn delivery(&self) -> ExpertRequestDelivery<'_> {
        ExpertRequestDelivery {
            sessions: self.store.as_ref(),
            workbench: self.store.as_ref(),
            content: self.store.as_ref(),
        }
    }

    async fn incoming(
        &self,
        viewer: u128,
        topic: Uuid,
    ) -> Result<
        (
            Vec<ideapot_application::IncomingExpertRequest>,
            LedgerPosition,
        ),
        Error,
    > {
        self.delivery()
            .incoming_reflected(&human(id(viewer)), topic)
            .await
    }

    async fn candidate_handles(&self, viewer: u128) -> Result<Vec<String>, Error> {
        self.delivery()
            .candidates(&human(id(viewer)), self.session)
            .await
            .map(|candidates| candidates.into_iter().map(|c| c.handle).collect())
    }
}

#[tokio::test]
async fn candidates_are_the_related_members_other_than_the_owner_in_handle_order() {
    let w = World::new(4).await;
    let events = w.store.event_count();
    let candidates = w
        .delivery()
        .candidates(&human(id(OWNER)), w.session)
        .await
        .unwrap();
    // The owner is related too and the bystander is a member but not related.
    assert_eq!(
        candidates
            .iter()
            .map(|c| (c.handle.as_str(), c.reason.as_str(), c.member_id))
            .collect::<Vec<_>>(),
        vec![
            ("alpha", "Ran the survey", id(COLLEAGUE)),
            ("zed", "Reviews the pilot", id(EXPERT)),
        ]
    );
    assert_eq!(w.store.event_count(), events, "suggesting records nothing");
    assert_eq!(w.session_questions_used().await, 1, "and charges nothing");

    // A removed member is no candidate, and rejoining does not relate them again.
    w.member(w.topic, id(COLLEAGUE), MembershipAction::Remove)
        .await;
    assert_eq!(w.candidate_handles(OWNER).await.unwrap(), vec!["zed"]);
    w.member(w.topic, id(COLLEAGUE), MembershipAction::Admit)
        .await;
    assert_eq!(w.candidate_handles(OWNER).await.unwrap(), vec!["zed"]);
    w.relate(w.topic, id(COLLEAGUE), "Back with a new reason")
        .await;
    let again = w
        .delivery()
        .candidates(&human(id(OWNER)), w.session)
        .await
        .unwrap();
    assert_eq!(again[0].reason, "Back with a new reason");

    // Nobody else related: an empty suggestion list, not an error.
    w.member(w.topic, id(COLLEAGUE), MembershipAction::Remove)
        .await;
    w.member(w.topic, id(EXPERT), MembershipAction::Remove)
        .await;
    assert!(w.candidate_handles(OWNER).await.unwrap().is_empty());
}

impl World {
    async fn session_questions_used(&self) -> u32 {
        self.store
            .session_content(self.session)
            .await
            .unwrap()
            .unwrap()
            .state
            .questions_used
    }
}

#[tokio::test]
async fn only_the_session_owner_can_list_candidates() {
    let w = World::new(4).await;
    for (label, viewer) in [
        ("recipient", EXPERT),
        ("related member", COLLEAGUE),
        ("other member", BYSTANDER),
        ("outsider", 99),
    ] {
        assert_eq!(
            w.candidate_handles(viewer).await,
            Err(Error::NotFound),
            "{label}"
        );
    }
    assert_eq!(
        w.delivery()
            .candidates(&human(id(OWNER)), id(12345))
            .await
            .map(|_| ()),
        Err(Error::NotFound),
        "unknown session"
    );
}

#[tokio::test]
async fn a_removed_owner_gets_no_candidates() {
    let w = World::new(4).await;
    w.member(w.topic, id(OWNER), MembershipAction::Remove).await;
    assert_eq!(w.candidate_handles(OWNER).await, Err(Error::NotFound));
}

#[tokio::test]
async fn the_recipient_reads_only_pending_requests_addressed_to_them() {
    let w = World::new(2).await;
    w.clock.set_time(2_000);
    let first = w.request_to(EXPERT, "Which sample?").await;
    assert_eq!(first.status, Status::Pending);
    // The limit is used up, so the next request is saved unresolved.
    w.clock.set_time(3_000);
    let blocked = w.request_to(EXPERT, "Which cohort?").await;
    assert_eq!(blocked.status, Status::Unresolved);
    let other = w.request_to(COLLEAGUE, "Who ran it?").await;
    assert_eq!(other.status, Status::Unresolved);

    let (shown, position) = w.incoming(EXPERT, w.topic).await.unwrap();
    assert_eq!(shown.len(), 1, "an unresolved request is never visible");
    let item = &shown[0];
    assert_eq!(item.request_id, first.request_id);
    assert_eq!(item.requester_handle, "owner");
    assert_eq!(
        (item.question.as_str(), item.reason.as_str()),
        ("Which sample?", "why Which sample?")
    );
    assert_eq!(item.context_topic_version, first.context_topic_version);
    assert_eq!(
        Some(item.dispatched_at_micros),
        first.dispatched_at_micros,
        "the owner's list and the recipient's read agree on when it was sent"
    );
    assert_eq!(position, LedgerPosition(w.store.event_count() as u64));

    // A different recipient in the same session sees nothing of it.
    assert!(w.incoming(COLLEAGUE, w.topic).await.unwrap().0.is_empty());

    // Raising the limit and resuming never sends by itself; the explicit send
    // makes the blocked request visible, newest first.
    raise_question_limit(
        w.store.as_ref(),
        w.store.as_ref(),
        &w.ids,
        &w.clock,
        &human(id(OWNER)),
        w.session,
        6,
        w.command(),
    )
    .await
    .unwrap();
    resume_ai_session(
        w.store.as_ref(),
        w.store.as_ref(),
        &w.ids,
        &w.clock,
        &human(id(OWNER)),
        w.session,
        w.command(),
    )
    .await
    .unwrap();
    assert_eq!(w.incoming(EXPERT, w.topic).await.unwrap().0.len(), 1);
    w.clock.set_time(4_000);
    let sent = w.dispatch(blocked.request_id).await;
    assert_eq!(sent.status, Status::Pending);
    let (shown, _) = w.incoming(EXPERT, w.topic).await.unwrap();
    assert_eq!(
        shown
            .iter()
            .map(|item| item.question.as_str())
            .collect::<Vec<_>>(),
        vec!["Which cohort?", "Which sample?"]
    );
    assert!(shown[0].dispatched_at_micros > shown[1].dispatched_at_micros);
}

#[tokio::test]
async fn other_members_and_outsiders_cannot_tell_a_request_exists() {
    let w = World::new(4).await;
    w.request_to(EXPERT, "Which sample?").await;
    // A related member with nothing addressed to them and an unrelated member
    // get the very same answer; a recipient-shaped probe reveals nothing.
    let nothing_for_related = w.incoming(COLLEAGUE, w.topic).await.unwrap();
    let nothing_for_bystander = w.incoming(BYSTANDER, w.topic).await.unwrap();
    assert!(nothing_for_related.0.is_empty());
    assert_eq!(nothing_for_related, nothing_for_bystander);
    // The requester is not the recipient either.
    assert!(w.incoming(OWNER, w.topic).await.unwrap().0.is_empty());
    // Non-members and unknown topics are indistinguishable "not found"s.
    assert_eq!(
        w.incoming(99, w.topic).await.map(|_| ()),
        Err(Error::NotFound)
    );
    assert_eq!(
        w.incoming(EXPERT, id(777)).await.map(|_| ()),
        Err(Error::NotFound)
    );
}

#[tokio::test]
async fn requests_do_not_cross_topics() {
    let w = World::new(4).await;
    w.request_to(EXPERT, "Which sample?").await;
    let elsewhere = w.open_topic("Other topic").await;
    w.member(elsewhere, id(EXPERT), MembershipAction::Admit)
        .await;
    w.relate(elsewhere, id(EXPERT), "Also reviews here").await;
    assert!(w.incoming(EXPERT, elsewhere).await.unwrap().0.is_empty());
    assert_eq!(w.incoming(EXPERT, w.topic).await.unwrap().0.len(), 1);
}

#[tokio::test]
async fn revoking_the_recipient_hides_the_request_and_relating_again_restores_it() {
    let w = World::new(4).await;
    w.request_to(EXPERT, "Which sample?").await;
    let owner_view = w.sent().await;
    assert!(owner_view[0].recipient_can_see);
    assert!(owner_view[0].dispatched_at_micros.is_some());
    assert_eq!(w.incoming(EXPERT, w.topic).await.unwrap().0.len(), 1);

    w.member(w.topic, id(EXPERT), MembershipAction::Remove)
        .await;
    assert_eq!(
        w.incoming(EXPERT, w.topic).await.map(|_| ()),
        Err(Error::NotFound)
    );
    let owner_view = w.sent().await;
    assert_eq!(owner_view[0].status, Status::Pending);
    assert!(!owner_view[0].recipient_can_see);
    assert_eq!(w.session_questions_used().await, 2, "the debit is kept");

    // Rejoining without being related again reveals nothing.
    w.member(w.topic, id(EXPERT), MembershipAction::Admit).await;
    assert!(w.incoming(EXPERT, w.topic).await.unwrap().0.is_empty());
    assert!(!w.sent().await[0].recipient_can_see);

    // Relating them again makes the current fact true, so it shows again.
    w.relate(w.topic, id(EXPERT), "Back on the pilot").await;
    assert_eq!(w.incoming(EXPERT, w.topic).await.unwrap().0.len(), 1);
    assert!(w.sent().await[0].recipient_can_see);
}

#[tokio::test]
async fn removing_the_requester_removes_the_request_from_the_recipient() {
    let w = World::new(4).await;
    w.request_to(EXPERT, "Which sample?").await;
    assert_eq!(w.incoming(EXPERT, w.topic).await.unwrap().0.len(), 1);
    w.member(w.topic, id(OWNER), MembershipAction::Remove).await;
    assert!(w.incoming(EXPERT, w.topic).await.unwrap().0.is_empty());
}

#[tokio::test]
async fn requests_from_every_session_in_the_topic_reach_the_recipient() {
    let w = World::new(4).await;
    w.request_to(EXPERT, "From the owner").await;
    // The colleague runs their own private session in the same topic and asks
    // the same expert too; both requests reach the expert, each with its own
    // requester.
    let colleague = human(id(COLLEAGUE));
    let opened = open_ai_session(
        w.store.as_ref(),
        w.store.as_ref(),
        &w.ids,
        &w.clock,
        &colleague,
        w.topic,
        Some(3),
    )
    .await
    .expect("colleague session");
    ask_question(
        w.store.as_ref(),
        w.store.as_ref(),
        w.store.as_ref(),
        w.store.as_ref(),
        &Model,
        &w.ids,
        &w.clock,
        &colleague,
        opened.session_id,
        w.command(),
        "colleague question".into(),
        None,
        None,
        "gpt-6-luna",
        Some(12000),
    )
    .await
    .expect("colleague answer");
    let turn = w
        .store
        .session_content(opened.session_id)
        .await
        .unwrap()
        .unwrap()
        .turns[0]
        .event_id;
    request_expert_clarification(
        w.store.as_ref(),
        w.store.as_ref(),
        &w.ids,
        &w.clock,
        &colleague,
        opened.session_id,
        w.command(),
        id(EXPERT),
        turn,
        "From the colleague".into(),
        "colleague reason".into(),
    )
    .await
    .expect("colleague request");
    let (shown, _) = w.incoming(EXPERT, w.topic).await.unwrap();
    let mut seen: Vec<_> = shown
        .iter()
        .map(|item| (item.requester_handle.as_str(), item.question.as_str()))
        .collect();
    seen.sort_unstable();
    assert_eq!(
        seen,
        vec![("alpha", "From the colleague"), ("owner", "From the owner")]
    );
    assert!(w.incoming(OWNER, w.topic).await.unwrap().0.is_empty());
}

#[derive(Clone, Copy)]
enum Op {
    Remove(u128),
    Admit(u128),
}

/// Reader that commits membership changes right around the narrow port read,
/// the window in which a revocation could slip between read and return.
struct Interleaved {
    inner: Arc<MemoryCommitPort>,
    before: Mutex<Vec<Op>>,
    after: Mutex<Vec<Op>>,
    ids: FakeId,
    clock: FakeClock,
    topic: Uuid,
    commands: AtomicU64,
}

impl Interleaved {
    async fn apply(&self, ops: Vec<Op>) {
        for op in ops {
            let (member, action) = match op {
                Op::Remove(member) => (member, MembershipAction::Remove),
                Op::Admit(member) => (member, MembershipAction::Admit),
            };
            handle_membership(
                self.inner.as_ref(),
                self.inner.clone(),
                &self.ids,
                &self.clock,
                &human(id(OWNER)),
                MembershipRequest {
                    command_id: Uuid::from_u128(
                        0xA000 + u128::from(self.commands.fetch_add(1, Ordering::SeqCst)),
                    ),
                    topic_id: self.topic,
                    member_id: id(member),
                    action,
                },
            )
            .await
            .expect("interleaved membership");
        }
    }
}

#[async_trait]
impl AccessReadPort for Interleaved {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        self.inner.topic_access_snapshot(topic_id).await
    }
    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.inner.topic_access_snapshots(principal).await
    }
}

#[async_trait]
impl AiSessionReadPort for Interleaved {
    async fn session_content(
        &self,
        session_id: Uuid,
    ) -> Result<Option<ideapot_application::AiSessionView>, PortError> {
        self.inner.session_content(session_id).await
    }
    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.inner.session_facts_for_topic(topic_id).await
    }
    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(AiSessionState, u64)>, PortError> {
        self.inner.session_facts(session_id).await
    }
    async fn topic_content(&self, topic_id: Uuid) -> Result<Option<TopicAiContext>, PortError> {
        self.inner.topic_content(topic_id).await
    }
    async fn current_data_processing(
        &self,
    ) -> Result<Option<(ideapot_application::DataProcessingApproved, LedgerPosition)>, PortError>
    {
        self.inner.current_data_processing().await
    }
    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.inner
            .expert_request_recipient(session_id, request_id)
            .await
    }
    async fn expert_requests_addressed_to(
        &self,
        topic_id: Uuid,
        recipient: Uuid,
    ) -> Result<AddressedExpertRequests, PortError> {
        let before = std::mem::take(&mut *self.before.lock());
        self.apply(before).await;
        let read = self
            .inner
            .expert_requests_addressed_to(topic_id, recipient)
            .await?;
        let after = std::mem::take(&mut *self.after.lock());
        self.apply(after).await;
        Ok(read)
    }
}

impl World {
    fn interleaved(&self, before: Vec<Op>, after: Vec<Op>) -> Interleaved {
        Interleaved {
            inner: self.store.clone(),
            before: Mutex::new(before),
            after: Mutex::new(after),
            ids: FakeId::new(50_000, 50_000),
            clock: FakeClock::new(5_000),
            topic: self.topic,
            commands: 0.into(),
        }
    }

    async fn incoming_through(
        &self,
        sessions: &Interleaved,
        viewer: u128,
    ) -> Result<
        (
            Vec<ideapot_application::IncomingExpertRequest>,
            LedgerPosition,
        ),
        Error,
    > {
        ExpertRequestDelivery {
            sessions,
            workbench: self.store.as_ref(),
            content: self.store.as_ref(),
        }
        .incoming_reflected(&human(id(viewer)), self.topic)
        .await
    }
}

#[tokio::test]
async fn a_revocation_committed_after_the_port_read_is_caught_by_the_second_snapshot() {
    // Removed after the read: the recipient is no longer a member.
    let w = World::new(4).await;
    w.request_to(EXPERT, "Which sample?").await;
    let reader = w.interleaved(vec![], vec![Op::Remove(EXPERT)]);
    assert_eq!(
        w.incoming_through(&reader, EXPERT).await.map(|_| ()),
        Err(Error::NotFound)
    );

    // Removed and re-admitted without being related: still a member, no longer related.
    let w = World::new(4).await;
    w.request_to(EXPERT, "Which sample?").await;
    let reader = w.interleaved(vec![], vec![Op::Remove(EXPERT), Op::Admit(EXPERT)]);
    let (shown, _) = w.incoming_through(&reader, EXPERT).await.unwrap();
    assert!(shown.is_empty());

    // The requester left after the read.
    let w = World::new(4).await;
    w.request_to(EXPERT, "Which sample?").await;
    let reader = w.interleaved(vec![], vec![Op::Remove(OWNER)]);
    let (shown, _) = w.incoming_through(&reader, EXPERT).await.unwrap();
    assert!(shown.is_empty());

    // Without a concurrent revocation the same reader returns the request.
    let w = World::new(4).await;
    w.request_to(EXPERT, "Which sample?").await;
    let reader = w.interleaved(vec![], vec![]);
    assert_eq!(
        w.incoming_through(&reader, EXPERT).await.unwrap().0.len(),
        1
    );
}

#[tokio::test]
async fn the_returned_position_is_the_earlier_of_the_two_snapshots() {
    let w = World::new(4).await;
    w.request_to(EXPERT, "Which sample?").await;
    let head_before = LedgerPosition(w.store.event_count() as u64);
    // A commit lands between the first snapshot and the port read, so the port
    // read reflects more of the ledger than the authorization snapshot did.
    let reader = w.interleaved(vec![Op::Admit(99)], vec![]);
    let (shown, position) = w.incoming_through(&reader, EXPERT).await.unwrap();
    assert_eq!(shown.len(), 1);
    assert_eq!(position, head_before);
    assert!(LedgerPosition(w.store.event_count() as u64) > position);
}
