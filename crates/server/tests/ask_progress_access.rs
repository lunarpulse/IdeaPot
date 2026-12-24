// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The private question's progress stream at the server-function boundary
//! (14.1): the stages reach the requester only, in order, carrying codes and
//! whole seconds only; every refusal before authorization is one `Completed`
//! with no stage; a requester who loses access gets no further stage, while a
//! check or read-back that fails as a storage error leaves the outcome
//! unknown and the same command replays it; the question's task outlives its
//! response; and progress writes nothing.
//!
//! The application state is one per test binary, so the tests share one
//! world, run one at a time, and each opens its own topics.
#![cfg(feature = "server")]
mod support {
    pub mod job;
}
use async_trait::async_trait;
use ideapot_application::{
    ports::identity::{with_request_principal, RequestIdentity},
    testkit::{
        acquisition_stub::AcquisitionStub,
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
        fakes::make_in_memory_ledger,
        render_stub::StubContentRenderPort,
    },
    *,
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind},
    Uuid,
};
use ideapot_web::{
    app_state::{init_app_state, AppState},
    routes::{ask_topic_ai, open_topic_ai_session},
    workbench::submit_workbench,
};
use ideapot_wire::{
    encode_frame, AiSessionWire, AskTopicAiRequestWire, JobFailureWire, JobKindWire,
    JobOutcomeWire, MaterialCitationWire, ProgressDecoder, ProgressFrameWire, ProgressStageWire,
    WorkbenchActionWire, WorkbenchCommandWire, PROGRESS_MAGIC, WIRE_SCHEMA_VERSION,
};
use std::{
    collections::HashMap,
    sync::{
        atomic::{AtomicBool, AtomicUsize, Ordering},
        Arc,
    },
    time::Duration,
};
use tokio::sync::{Mutex, Notify, OnceCell};

const OWNER: Uuid = Uuid::from_u128(1);
const MEMBER: Uuid = Uuid::from_u128(2);
const CONSULTANT: Uuid = Uuid::from_u128(3);
/// A question whose model call fails as unavailable.
const FAILING: &str = "Failing model sentinel";
const QUESTION_LIMIT: u32 = 2;

fn actor(id: Uuid) -> Principal {
    Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    }
}

/// Every request the model received, in order.
static SEEN: std::sync::Mutex<Vec<ModelRequest>> = std::sync::Mutex::new(Vec::new());

struct Model;

#[async_trait]
impl ModelPort for Model {
    async fn answer(&self, request: ModelRequest) -> Result<ModelAnswer, ModelError> {
        SEEN.lock().expect("seen").push(request.clone());
        if request.data.contains(FAILING) {
            return Err(ModelError::Unavailable);
        }
        Ok(ModelAnswer {
            claim_draft: None,
            automatic_question: None,
            automatic_review: None,
            automatic_context_check: None,
            expert_suggestion: None,
            evidence: vec!["Private answer sentinel".into()],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 0,
            follow_up: None,
            partial_perspective: Default::default(),
            stale: Vec::new(),
            coverage: Vec::new(),
            key_questions: Vec::new(),
            clarification: None,
        })
    }
}

/// What the stage hook does for one question.
#[derive(Clone)]
enum Pace {
    /// Moves the clock on by this many milliseconds after each stage.
    Advance(i64),
    /// The topic owner removes the requester after context assembly.
    RemoveAfterContext { topic: Uuid, member: Uuid },
    /// Context assembly waits until the test releases it.
    HoldAfterContext { release: Arc<Notify> },
    /// The next access check after this stage fails as a storage error.
    FailAccessAfter(ProgressStageWire),
}

/// The application state's access reads: the store's, except that the next
/// check can be made to fail once as a storage error.
struct FlakyAccess {
    store: Arc<MemoryCommitPort>,
    failing: AtomicBool,
}

impl FlakyAccess {
    fn fail_next(&self) {
        self.failing.store(true, Ordering::SeqCst);
    }
}

#[async_trait]
impl AccessReadPort for FlakyAccess {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<TopicAccessSnapshot>, PortError> {
        if self.failing.swap(false, Ordering::SeqCst) {
            return Err(PortError::Unavailable("access_store_down".into()));
        }
        self.store.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<TopicAccessSnapshot>, PortError> {
        self.store.topic_access_snapshots(principal).await
    }
}

/// The application state's stage hook, paced per question.
struct Hook {
    store: Arc<MemoryCommitPort>,
    access: Arc<FlakyAccess>,
    clock: Arc<FakeClock>,
    ids: FakeId,
    paces: std::sync::Mutex<HashMap<String, Pace>>,
}

impl Hook {
    fn pace(&self, question: &str, pace: Pace) {
        self.paces
            .lock()
            .expect("paces")
            .insert(question.to_owned(), pace);
    }
}

#[async_trait]
impl StageHook for Hook {
    async fn after_stage(&self, _job: JobKindWire, stage: ProgressStageWire, question: &str) {
        let pace = self.paces.lock().expect("paces").get(question).cloned();
        match pace {
            Some(Pace::Advance(millis)) => self.clock.set_time(self.clock.now_millis() + millis),
            Some(Pace::RemoveAfterContext { topic, member })
                if stage == ProgressStageWire::ContextAssembly =>
            {
                handle_membership(
                    self.store.as_ref(),
                    self.store.clone(),
                    &self.ids,
                    self.clock.as_ref(),
                    &actor(OWNER),
                    MembershipRequest {
                        command_id: Uuid::now_v7(),
                        topic_id: topic,
                        member_id: member,
                        action: MembershipAction::Remove,
                    },
                )
                .await
                .expect("removal");
            }
            Some(Pace::HoldAfterContext { release })
                if stage == ProgressStageWire::ContextAssembly =>
            {
                release.notified().await;
            }
            Some(Pace::FailAccessAfter(after)) if stage == after => self.access.fail_next(),
            _ => {}
        }
    }
}

struct World {
    store: Arc<MemoryCommitPort>,
    clock: Arc<FakeClock>,
    ids: FakeId,
    hook: Arc<Hook>,
    rings: Arc<AtomicUsize>,
}

static WORLD: OnceCell<World> = OnceCell::const_new();
static SERIAL: Mutex<()> = Mutex::const_new(());

async fn world() -> &'static World {
    WORLD
        .get_or_init(|| async {
            let store = Arc::new(MemoryCommitPort::default());
            for (id, handle) in [(OWNER, "junho"), (MEMBER, "jimin"), (CONSULTANT, "minseo")] {
                store.set_handle(id, handle);
            }
            let clock = Arc::new(FakeClock::new(1_700_000_000_000));
            let access = Arc::new(FlakyAccess {
                store: store.clone(),
                failing: AtomicBool::new(false),
            });
            let hook = Arc::new(Hook {
                store: store.clone(),
                access: access.clone(),
                clock: clock.clone(),
                ids: FakeId::new(50_000, 500_000),
                paces: Default::default(),
            });
            let rings = Arc::new(AtomicUsize::new(0));
            let doorbell = rings.clone();
            let (writer, ledger) = make_in_memory_ledger();
            init_app_state(AppState {
                ledger_writer: Box::new(writer),
                ledger_reader: Box::new(ledger),
                renderer: Box::new(StubContentRenderPort::new()),
                acquisition: Box::new(AcquisitionStub::with_error(
                    ideapot_application::ports::acquisition::AcquisitionError::InvalidFormat(
                        "unused".into(),
                    ),
                )),
                id_port: Box::new(FakeId::new(10_000, 100_000)),
                clock_port: clock.clone(),
                identity: Box::new(RequestIdentity),
                cursor: Arc::new(ideapot_adapters::cursor::ChaChaCursorToken::new([1; 32])),
                topic_commit: Some(store.clone()),
                topic_content: Some(store.clone()),
                blob_store: Some(Arc::new(MemoryBlobStore::new())),
                topic_access: Some(access),
                topic_list: None,
                workbench_read: Some(store.clone()),
                data_processing_read: None,
                ai_session_read: Some(store.clone()),
                ai_model: Some(Arc::new(Model)),
                ai_model_id: Some("test-model".into()),
                ai_question_limit: Some(QUESTION_LIMIT),
                ai_context_input_budget: Some(1500),
                ai_stage_hook: Some(hook.clone()),
                durable_doorbell: Arc::new(move |_| {
                    doorbell.fetch_add(1, Ordering::SeqCst);
                }),
                extraction: Some(Arc::new(StubExtractionPort::new())),
                connector: None,
            });
            World {
                store,
                clock,
                ids: FakeId::new(100, 1000),
                hook,
                rings,
            }
        })
        .await
}

/// A topic of the owner with `members` admitted.
async fn topic(w: &World, members: &[Uuid]) -> Uuid {
    let topic = handle_open_topic(
        w.store.as_ref(),
        &w.ids,
        w.clock.as_ref(),
        &actor(OWNER),
        OpenTopicRequest {
            command_id: Uuid::now_v7(),
            title: "Pilot rollout".into(),
            purpose: "Decide the pilot".into(),
        },
    )
    .await
    .expect("topic")
    .topic_id;
    for member in members {
        handle_membership(
            w.store.as_ref(),
            w.store.clone(),
            &w.ids,
            w.clock.as_ref(),
            &actor(OWNER),
            MembershipRequest {
                command_id: Uuid::now_v7(),
                topic_id: topic,
                member_id: *member,
                action: MembershipAction::Admit,
            },
        )
        .await
        .expect("membership");
    }
    topic
}

/// Approves each of `topics`; one topic's approval is its own and leaves the others as they were.
async fn approve(w: &World, topics: Vec<Uuid>) {
    approve_data_processing(
        w.store.as_ref(),
        &w.ids,
        w.clock.as_ref(),
        &actor(OWNER),
        ApproveDataProcessing {
            provider: "openai".into(),
            model_id: "test-model".into(),
            purpose: "demo".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            criteria: Default::default(),
            approved_topic_ids: topics,
            approver_id: OWNER,
        },
        Uuid::now_v7(),
    )
    .await
    .expect("approval");
}

/// Withdraws `topic`'s own approval and no other.
async fn revoke(w: &World, topic: Uuid) {
    revoke_data_processing(
        w.store.as_ref(),
        w.store.as_ref(),
        &w.ids,
        w.clock.as_ref(),
        &actor(OWNER),
        RevokeDataProcessingApproval {
            topic_id: topic,
            provider: "openai".into(),
            purpose: "demo".into(),
            revoked_by: OWNER,
        },
        Uuid::now_v7(),
    )
    .await
    .expect("withdrawal");
}

async fn session(who: Uuid, topic: Uuid) -> AiSessionWire {
    with_request_principal(Some(actor(who)), open_topic_ai_session(topic.to_string()))
        .await
        .expect("session")
}

fn request(session_id: &str, command_id: Uuid, question: &str) -> AskTopicAiRequestWire {
    AskTopicAiRequestWire {
        session_id: session_id.to_owned(),
        command_id: command_id.to_string(),
        question: question.to_owned(),
        objection_id: None,
        facilitation_mode: None,
    }
}

/// The whole response body of `who` asking `request`.
async fn ask(who: Uuid, request: AskTopicAiRequestWire) -> Vec<u8> {
    let stream = with_request_principal(Some(actor(who)), ask_topic_ai(request))
        .await
        .expect("a stream, refusals included");
    support::job::body(stream).await
}

/// The stages and elapsed seconds of the `Progress` frames, in order.
fn stages(frames: &[ProgressFrameWire]) -> Vec<(ProgressStageWire, u32)> {
    frames
        .iter()
        .filter_map(|frame| match frame {
            ProgressFrameWire::Progress {
                stage, elapsed_s, ..
            } => Some((*stage, *elapsed_s)),
            _ => None,
        })
        .collect()
}

fn outcome(frames: &[ProgressFrameWire]) -> &JobOutcomeWire {
    match frames.last() {
        Some(ProgressFrameWire::Completed { outcome, .. }) => outcome,
        other => panic!("no outcome: {other:?}"),
    }
}

/// The body of a stream that is exactly one refusal.
fn refusal(code: JobFailureWire) -> Vec<u8> {
    let mut body = PROGRESS_MAGIC.to_vec();
    body.extend(
        encode_frame(&ProgressFrameWire::Completed {
            schema_version: WIRE_SCHEMA_VERSION,
            outcome: JobOutcomeWire::Refused(code),
        })
        .expect("frame"),
    );
    body
}

/// The JSON of each frame, split by its length prefix.
fn raw_frames(body: &[u8]) -> Vec<&[u8]> {
    let mut rest = &body[PROGRESS_MAGIC.len()..];
    let mut frames = Vec::new();
    while let Some((length, tail)) = rest.split_first_chunk::<4>() {
        let length = usize::try_from(u32::from_be_bytes(*length)).expect("length");
        let (frame, tail) = tail.split_at(length);
        frames.push(frame);
        rest = tail;
    }
    frames
}

/// Exactly the keys of a `Progress` frame; any other key fails to decode.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct ProgressKeys {
    schema_version: u32,
    frame: String,
    job: String,
    stage: String,
    elapsed_s: u32,
}

/// Whether `text` holds a UUID-shaped run (8-4-4-4-12 hex digits).
fn has_uuid(text: &str) -> bool {
    text.as_bytes().windows(36).any(|window| {
        window.iter().enumerate().all(|(index, byte)| {
            if [8, 13, 18, 23].contains(&index) {
                *byte == b'-'
            } else {
                byte.is_ascii_hexdigit()
            }
        })
    })
}

#[tokio::test]
async fn stages_reach_only_the_requester_in_order() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let topic = topic(w, &[MEMBER]).await;
    approve(w, vec![topic]).await;
    let session = session(OWNER, topic).await;
    let question = "Stage order sentinel";
    w.hook.pace(question, Pace::Advance(1_500));
    let rings = w.rings.load(Ordering::SeqCst);

    let body = ask(
        OWNER,
        request(&session.session_id, Uuid::now_v7(), question),
    )
    .await;
    let frames = support::job::frames(&body);
    assert_eq!(
        stages(&frames),
        [
            (ProgressStageWire::ContextAssembly, 0),
            (ProgressStageWire::ModelWait, 1),
            (ProgressStageWire::Recording, 3),
        ]
    );
    let JobOutcomeWire::Answered { session: answered } = outcome(&frames) else {
        panic!("answered: {frames:?}");
    };
    assert_eq!(answered.turns.len(), 1);
    assert_eq!(answered.turns[0].question, question);
    assert_eq!(answered.remaining, QUESTION_LIMIT - 1);

    // A `Progress` frame is codes and whole seconds only: exactly its keys,
    // no question text, no identifier.
    let raw = raw_frames(&body);
    assert_eq!(raw.len(), frames.len());
    let progress: Vec<(String, u32)> = raw[..raw.len() - 1]
        .iter()
        .map(|frame| {
            let text = std::str::from_utf8(frame).expect("UTF-8 JSON");
            assert!(!text.contains(question), "{text}");
            assert!(!text.contains("sentinel"), "{text}");
            assert!(!has_uuid(text), "{text}");
            let keys: ProgressKeys = serde_json::from_str(text).expect("exactly the keys");
            assert_eq!(
                (keys.schema_version, keys.frame.as_str(), keys.job.as_str()),
                (WIRE_SCHEMA_VERSION, "Progress", "PrivateQuestion"),
            );
            (keys.stage, keys.elapsed_s)
        })
        .collect();
    assert_eq!(
        progress,
        [
            ("ContextAssembly".to_owned(), 0),
            ("ModelWait".to_owned(), 1),
            ("Recording".to_owned(), 3),
        ]
    );
    // Regression guard: the sink rings no doorbell for the progress. The count
    // watches `durable_doorbell`, the change feed's trigger, so it fails if a
    // doorbell call is added to the sink; it does not observe the SSE stream.
    assert_eq!(w.rings.load(Ordering::SeqCst), rings);
}

#[tokio::test]
async fn missing_and_foreign_sessions_get_the_same_refusal_before_any_stage() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let topic = topic(w, &[MEMBER]).await;
    approve(w, vec![topic]).await;
    session(OWNER, topic).await;
    let foreign = session(MEMBER, topic).await;
    let events = w.store.event_count();

    let missing = ask(
        OWNER,
        request(
            &Uuid::now_v7().to_string(),
            Uuid::now_v7(),
            "Missing sentinel",
        ),
    )
    .await;
    let foreign = ask(
        OWNER,
        request(&foreign.session_id, Uuid::now_v7(), "Foreign sentinel"),
    )
    .await;
    assert_eq!(
        missing, foreign,
        "the two refusals are byte for byte the same"
    );
    assert_eq!(missing, refusal(JobFailureWire::NotFound));
    assert_eq!(w.store.event_count(), events);
}

#[tokio::test]
async fn budget_and_approval_refusals_send_no_progress() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let spent = topic(w, &[]).await;
    let unapproved = topic(w, &[]).await;
    approve(w, vec![spent, unapproved]).await;
    let spent_session = session(OWNER, spent).await;
    let unapproved_session = session(OWNER, unapproved).await;
    for index in 0..QUESTION_LIMIT {
        let stream = with_request_principal(
            Some(actor(OWNER)),
            ask_topic_ai(request(
                &spent_session.session_id,
                Uuid::now_v7(),
                &format!("Spending sentinel {index}"),
            )),
        )
        .await
        .expect("a stream");
        support::job::answered(stream).await;
    }
    // The second topic's approval is withdrawn; the first topic's stays.
    revoke(w, unapproved).await;
    let events = w.store.event_count();

    let exhausted = ask(
        OWNER,
        request(&spent_session.session_id, Uuid::now_v7(), "Over budget"),
    )
    .await;
    assert_eq!(exhausted, refusal(JobFailureWire::BudgetExhausted));
    let denied = ask(
        OWNER,
        request(&unapproved_session.session_id, Uuid::now_v7(), "Unapproved"),
    )
    .await;
    assert_eq!(denied, refusal(JobFailureWire::Denied));
    assert_eq!(w.store.event_count(), events);
}

#[tokio::test]
async fn access_lost_mid_run_stops_further_stages() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let topic = topic(w, &[MEMBER]).await;
    approve(w, vec![topic]).await;
    let session = session(MEMBER, topic).await;
    let question = "Access loss sentinel";
    w.hook.pace(
        question,
        Pace::RemoveAfterContext {
            topic,
            member: MEMBER,
        },
    );
    let events = w.store.event_count();

    let body = ask(
        MEMBER,
        request(&session.session_id, Uuid::now_v7(), question),
    )
    .await;
    let frames = support::job::frames(&body);
    assert_eq!(stages(&frames), [(ProgressStageWire::ContextAssembly, 0)]);
    assert_eq!(
        outcome(&frames),
        &JobOutcomeWire::Refused(JobFailureWire::NotFound)
    );
    // Only the removal was recorded; the question committed nothing.
    assert_eq!(w.store.event_count(), events + 1);
}

#[tokio::test]
async fn dropping_the_stream_does_not_cancel_the_commit() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let topic = topic(w, &[]).await;
    approve(w, vec![topic]).await;
    let opened = session(OWNER, topic).await;
    let question = "Dropped stream sentinel";
    let release = Arc::new(Notify::new());
    w.hook.pace(
        question,
        Pace::HoldAfterContext {
            release: release.clone(),
        },
    );
    let command_id = Uuid::now_v7();

    // Read up to the first stage, then leave.
    let mut stream = with_request_principal(
        Some(actor(OWNER)),
        ask_topic_ai(request(&opened.session_id, command_id, question)),
    )
    .await
    .expect("a stream");
    let mut decoder = ProgressDecoder::new();
    let mut first = Vec::new();
    while first.is_empty() {
        let chunk = stream
            .next()
            .await
            .expect("the first stage")
            .expect("chunk");
        first = decoder.push(&chunk).expect("frames");
    }
    assert_eq!(stages(&first), [(ProgressStageWire::ContextAssembly, 0)]);
    drop(stream);
    release.notify_one();

    // The question still lands: one turn, one question spent.
    let mut reopened = session(OWNER, topic).await;
    for _ in 0..500 {
        if !reopened.turns.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        reopened = session(OWNER, topic).await;
    }
    assert_eq!(reopened.turns.len(), 1, "the question committed");
    assert_eq!(reopened.turns[0].question, question);
    assert_eq!(reopened.remaining, opened.remaining - 1);

    // The same command again replays the result without any stage.
    let body = ask(OWNER, request(&opened.session_id, command_id, question)).await;
    let frames = support::job::frames(&body);
    assert!(stages(&frames).is_empty(), "{frames:?}");
    let JobOutcomeWire::Answered { session: replayed } = outcome(&frames) else {
        panic!("answered: {frames:?}");
    };
    assert_eq!(replayed.turns, reopened.turns);
    assert_eq!(replayed.remaining, reopened.remaining);
}

/// A question whose stream ended without `Completed` (its outcome unknown to
/// the requester) at `stages`: it was still recorded exactly once, and the
/// same command sent again replays that result with no stage.
async fn unknown_then_replayed(
    topic: Uuid,
    opened: &AiSessionWire,
    command_id: Uuid,
    question: &str,
    expected: &[(ProgressStageWire, u32)],
) {
    let body = ask(OWNER, request(&opened.session_id, command_id, question)).await;
    assert!(body.starts_with(&PROGRESS_MAGIC), "a progress stream");
    let frames = ProgressDecoder::new()
        .push(&body)
        .expect("well-formed frames");
    assert!(
        !frames
            .iter()
            .any(|frame| matches!(frame, ProgressFrameWire::Completed { .. })),
        "no outcome: {frames:?}"
    );
    assert_eq!(stages(&frames), expected);

    // The question's task went on after its stream closed.
    let mut reopened = session(OWNER, topic).await;
    for _ in 0..500 {
        if !reopened.turns.is_empty() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
        reopened = session(OWNER, topic).await;
    }
    assert_eq!(reopened.turns.len(), 1, "the question committed");
    assert_eq!(reopened.turns[0].question, question);
    assert_eq!(reopened.remaining, opened.remaining - 1);

    let body = ask(OWNER, request(&opened.session_id, command_id, question)).await;
    let frames = support::job::frames(&body);
    assert!(stages(&frames).is_empty(), "{frames:?}");
    let JobOutcomeWire::Answered { session: replayed } = outcome(&frames) else {
        panic!("answered: {frames:?}");
    };
    assert_eq!(replayed.turns, reopened.turns);
    assert_eq!(replayed.remaining, reopened.remaining);
    let after = session(OWNER, topic).await;
    assert_eq!(after.turns, reopened.turns, "recorded exactly once");
    assert_eq!(
        after.remaining,
        opened.remaining - 1,
        "charged exactly once"
    );
}

/// An access check that fails as a storage error says nothing about access:
/// the stream ends without `Completed` (never "nothing was used") while the
/// question goes on and is recorded.
#[tokio::test]
async fn an_access_check_that_fails_mid_run_leaves_the_outcome_unknown() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let topic = topic(w, &[]).await;
    approve(w, vec![topic]).await;
    let opened = session(OWNER, topic).await;
    let question = "Access storage failure sentinel";
    w.hook.pace(
        question,
        Pace::FailAccessAfter(ProgressStageWire::ContextAssembly),
    );
    unknown_then_replayed(
        topic,
        &opened,
        Uuid::now_v7(),
        question,
        &[(ProgressStageWire::ContextAssembly, 0)],
    )
    .await;
}

/// A recorded question whose session fails to be read back (here its access
/// check, as a storage error) is an unknown outcome, not a refusal.
#[tokio::test]
async fn a_recorded_question_whose_session_cannot_be_read_back_is_an_unknown_outcome() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let topic = topic(w, &[]).await;
    approve(w, vec![topic]).await;
    let opened = session(OWNER, topic).await;
    let question = "Read back failure sentinel";
    w.hook.pace(
        question,
        Pace::FailAccessAfter(ProgressStageWire::Recording),
    );
    unknown_then_replayed(
        topic,
        &opened,
        Uuid::now_v7(),
        question,
        &[
            (ProgressStageWire::ContextAssembly, 0),
            (ProgressStageWire::ModelWait, 0),
            (ProgressStageWire::Recording, 0),
        ],
    )
    .await;
}

#[tokio::test]
async fn a_model_failure_debits_once_without_recording_an_answer() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let topic = topic(w, &[]).await;
    approve(w, vec![topic]).await;
    let opened = session(OWNER, topic).await;
    let events = w.store.event_count();

    let body = ask(OWNER, request(&opened.session_id, Uuid::now_v7(), FAILING)).await;
    let frames = support::job::frames(&body);
    assert_eq!(
        stages(&frames),
        [
            (ProgressStageWire::ContextAssembly, 0),
            (ProgressStageWire::ModelWait, 0),
        ]
    );
    assert_eq!(
        outcome(&frames),
        &JobOutcomeWire::Refused(JobFailureWire::CallUnavailable)
    );
    assert_eq!(w.store.event_count(), events + 1);
    let reopened = session(OWNER, topic).await;
    assert!(reopened.turns.is_empty());
    assert_eq!(reopened.remaining, opened.remaining - 1);
}

/// The ledger count compares the streamed question with the same question
/// asked without progress. The doorbell count is a regression guard against
/// a doorbell call added to the sink, not an observation of the SSE stream.
#[tokio::test]
async fn progress_adds_no_ledger_event_and_rings_no_doorbell() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let quiet = topic(w, &[]).await;
    let streamed = topic(w, &[]).await;
    approve(w, vec![quiet, streamed]).await;
    let quiet_session = session(OWNER, quiet).await;
    let streamed_session = session(OWNER, streamed).await;
    let model = Model;
    let ids = FakeId::new(70_000, 700_000);
    let rings = w.rings.load(Ordering::SeqCst);

    // The same question without progress, straight through the application.
    let before = w.store.event_count();
    ask_question(
        &AiSessionModelPorts {
            commit: w.store.as_ref(),
            reader: w.store.as_ref(),
            workbench: w.store.as_ref(),
            content: w.store.as_ref(),
            model: &model,
            ids: &ids,
            clock: w.clock.as_ref(),
        },
        &actor(OWNER),
        AskQuestionRequest {
            answer_language: ideapot_application::AnswerLanguage::English,
            session_id: Uuid::parse_str(&quiet_session.session_id).expect("id"),
            command_id: Uuid::now_v7(),
            question: "Ledger sentinel".into(),
            objection_id: None,
            facilitation_mode: None,
            model_id: "test-model",
            input_budget: Some(1500),
        },
    )
    .await
    .expect("answered without progress");
    let without_progress = w.store.event_count() - before;

    let before = w.store.event_count();
    let body = ask(
        OWNER,
        request(
            &streamed_session.session_id,
            Uuid::now_v7(),
            "Ledger sentinel",
        ),
    )
    .await;
    let frames = support::job::frames(&body);
    assert_eq!(stages(&frames).len(), 3);
    assert!(matches!(outcome(&frames), JobOutcomeWire::Answered { .. }));
    assert_eq!(w.store.event_count() - before, without_progress);
    assert_eq!(
        w.rings.load(Ordering::SeqCst),
        rings,
        "the sink rang no doorbell"
    );
}

#[tokio::test]
async fn hidden_materials_do_not_change_the_progress_frames() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let plain = topic(w, &[CONSULTANT]).await;
    let hidden = topic(w, &[CONSULTANT]).await;
    approve(w, vec![plain, hidden]).await;
    // Only in the second topic: the consultant's own material and a claim
    // citing it, neither of which the owner may see.
    let material = with_request_principal(
        Some(actor(CONSULTANT)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: hidden,
            action: WorkbenchActionWire::RegisterMaterial {
                filename: "note.md".into(),
                title: "Hidden consultant note".into(),
                body: "Hidden consultant body".into(),
                audience: "Only me".into(),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                attachment: None,
                interpretation: None,
                position: None,
                offline: None,
            },
        }),
    )
    .await
    .expect("hidden material")
    .target_id;
    with_request_principal(
        Some(actor(CONSULTANT)),
        submit_workbench(WorkbenchCommandWire {
            command_id: Uuid::now_v7(),
            topic_id: hidden,
            action: WorkbenchActionWire::RecordClaim {
                body: "Hidden claim body".into(),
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
        }),
    )
    .await
    .expect("hidden claim");

    let mut progress = Vec::new();
    for (topic, question) in [(plain, "Plain sentinel"), (hidden, "Hidden sentinel")] {
        w.hook.pace(question, Pace::Advance(1_200));
        let opened = session(OWNER, topic).await;
        let body = ask(OWNER, request(&opened.session_id, Uuid::now_v7(), question)).await;
        let frames = support::job::frames(&body);
        assert!(matches!(outcome(&frames), JobOutcomeWire::Answered { .. }));
        progress.push(
            frames
                .iter()
                .filter_map(|frame| match frame {
                    ProgressFrameWire::Progress { job, .. } => Some(*job),
                    _ => None,
                })
                .zip(stages(&frames))
                .collect::<Vec<(JobKindWire, (ProgressStageWire, u32))>>(),
        );
    }
    assert_eq!(progress[0].len(), 3);
    assert_eq!(progress[0], progress[1]);
}

/// Runs `call` as a server function of a request that carries `cookie`.
async fn with_cookie<T>(cookie: &str, call: impl std::future::Future<Output = T>) -> T {
    let (parts, ()) = dioxus::fullstack::http::Request::builder()
        .uri("/")
        .header("cookie", cookie)
        .body(())
        .expect("request")
        .into_parts();
    dioxus::fullstack::FullstackContext::new(parts)
        .scope(call)
        .await
}

fn language_sentences(request: &ModelRequest) -> (usize, usize) {
    (
        request
            .instructions
            .matches(ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_EN)
            .count(),
        request
            .instructions
            .matches(ideapot_application::ANSWER_LANGUAGE_INSTRUCTION_KO)
            .count(),
    )
}

#[tokio::test]
async fn the_screen_language_cookie_reaches_the_model_of_a_job_and_of_an_expert_suggestion() {
    let _serial = SERIAL.lock().await;
    let w = world().await;
    let topic = topic(w, &[MEMBER]).await;
    handle_membership(
        w.store.as_ref(),
        w.store.clone(),
        &w.ids,
        w.clock.as_ref(),
        &actor(OWNER),
        MembershipRequest {
            command_id: Uuid::now_v7(),
            topic_id: topic,
            member_id: MEMBER,
            action: MembershipAction::Relate {
                reason: "Knows the pilot".into(),
            },
        },
    )
    .await
    .expect("related");
    approve(w, vec![topic]).await;
    let opened = session(OWNER, topic).await;

    let stream = with_cookie(
        "theme=dark; ip_locale=ko",
        with_request_principal(
            Some(actor(OWNER)),
            ask_topic_ai(request(
                &opened.session_id,
                Uuid::now_v7(),
                "Cookie language question",
            )),
        ),
    )
    .await
    .expect("a stream");
    support::job::answered(stream).await;
    let suggested = with_cookie(
        "ip_locale=ko",
        with_request_principal(
            Some(actor(OWNER)),
            ideapot_web::expert_request::suggest_expert_recipients(
                ideapot_wire::ExpertSuggestionRequestWire {
                    session_id: opened.session_id.clone(),
                    command_id: Uuid::now_v7().to_string(),
                    question: "Cookie language expert question".into(),
                },
            ),
        ),
    )
    .await;
    // The recorded order may be refused by the test model's empty reply; the
    // request that reached it is what this test reads.
    let _ = suggested;

    let seen = SEEN.lock().expect("seen").clone();
    let job = seen
        .iter()
        .find(|request| request.data.contains("Cookie language question"))
        .expect("the job's request");
    let expert = seen
        .iter()
        .find(|request| request.data.contains("Cookie language expert question"))
        .expect("the suggestion's request");
    assert_eq!(language_sentences(job), (0, 1));
    assert_eq!(language_sentences(expert), (0, 1));
}
