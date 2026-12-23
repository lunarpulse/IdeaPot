// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 6 context-changing client statement persistence scenario.

use super::client_relay_support::lp;
use super::officialization::officialization_events;
use super::*;

/// Epic 6 entry 3: a client answer the recorder marks as changing claims,
/// invariants or the decision records the normalized marks on the relay
/// stream and, in that one batch, advances the topic with the
/// client-statement cause, opens reconsideration of official version 1 and
/// halts its irreversible execution. The marked batch declares the judged
/// claim and decision streams; an unmarked answer stays entry 1's two-stream
/// batch. Replays, a mismatched retry, unknown or wrong-kind targets, a
/// marked claim reviewed after the judged snapshot (and an unmarked claim
/// that is not), every commit fault and the S-09 and official reads behave
/// the same on every backend.
pub(super) async fn client_relay_context(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::execution::{
        register_execution, ExecutionReceipt, RegisterExecutionRequest,
    };
    use crate::services::impact::ImpactReviewService;
    use crate::services::official::OfficialContentService;
    use crate::services::reconsideration::{
        fold_reconsiderations, official_agreement_state, OfficialAgreementState,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        client_relay_stream_id, context_cause, fold_client_relay, pose_client_question,
        record_client_answer, ClientChannel, ClientContextMark, ClientContextTarget,
        ClientRelayError, ClientRelayEvent, ClientRelayReceipt, ClientStatementKind,
        ClientStatementRecorded, DecisionOfficialized, ExecutionEvent, ExecutionJudgmentRequested,
        JudgmentRequestEffect, OfficialAgreement, PoseClientQuestionRequest, ReconsiderationEvent,
        ReconsiderationOpened, RecordClientAnswerRequest, Reversibility, TopicCommandPorts,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{
        ClientChannelWire, ClientContextTargetKindWire, ClientContextTargetWire,
        ClientStatementKindWire, ExecutionStateWire, ImpactCauseKindWire, ImpactChangeWire,
        ImpactClaimReviewWire, ImpactClaimRoleWire, ImpactClaimWire, ImpactClientStatementWire,
        ImpactReconsiderationWire, JudgmentRequestEffectWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x6A300);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x6A310);
    const CLAIM_A: Uuid = Uuid::from_u128(0x6A311);
    const CLAIM_B: Uuid = Uuid::from_u128(0x6A312);
    const INVARIANT: Uuid = Uuid::from_u128(0x6A313);
    const RANDOM: Uuid = Uuid::from_u128(0x6A3FE);
    const OUTSIDER: Uuid = Uuid::from_u128(0x6A3FF);
    const OWNER_HANDLE: &str = "context_owner";
    const MEMBER_HANDLE: &str = "context_member";
    const CLAIM_A_BODY: &str = "Teams keep meeting notes";
    const CLAIM_B_BODY: &str = "The office has two floors";
    const WORDING: &str = "Adopt a written-decision pilot";
    const QUESTION: &str = "Do your teams keep meeting notes?";
    const QUOTE_ONE: &str = "Only the March pilot team keeps notes.";
    const SPEAKER_ONE: &str = "Ms. Han, client PM";
    const QUOTE_TWO: &str = "We will confirm with the other teams.";
    const SPEAKER_TWO: &str = "Mr. Lee, client lead";
    const QUOTE_THREE: &str = "No team keeps notes after all.";
    /// 2025-11-03 00:00 UTC, before the fixed clock.
    const SAID_ON: i64 = 1_762_128_000_000_000;
    const NOW_MILLIS: i64 = 1_762_300_000_000;
    const NOW_MICROS: i64 = NOW_MILLIS * 1_000;

    type Numbers = (u64, Option<u64>, Option<u64>);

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
            content_id: Uuid::from_u128(0x6A320 + counter),
            version: 1,
        }
    }
    fn issued(counter: u128) -> ContentRef {
        ContentRef {
            content_id: Uuid::from_u128(counter),
            version: 1,
        }
    }
    /// Declared stream versions in the batch's own order.
    fn declarations(candidate: &CommitBatch) -> Vec<(Uuid, u64)> {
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
    fn recorded_statement(recorded: &RecordedDomainEvent) -> &ClientStatementRecorded {
        match &recorded.event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event)) => event,
            other => panic!("client_relay_context: not a client statement: {other:?}"),
        }
    }
    fn numbers(receipt: &ClientRelayReceipt) -> Numbers {
        (
            receipt.question,
            receipt.statement,
            receipt.context_topic_version,
        )
    }
    fn invalid(error: ClientRelayError) -> Result<Numbers, WorkbenchError> {
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&error),
        ))
    }
    /// Every event of one command: the stream it lands on, its causation
    /// (the command key, else the statement it reacts to) and the AD-7
    /// envelope; no topic-wide guard.
    fn assert_headers(
        candidate: &CommitBatch,
        who: Uuid,
        command: u128,
        placement: &[(Uuid, Uuid)],
    ) {
        assert!(candidate.topic_guard.is_none());
        assert_eq!(candidate.events.len(), placement.len());
        for (recorded, (stream, causation)) in candidate.events.iter().zip(placement) {
            assert_eq!(recorded.header.stream_id, *stream);
            assert_eq!(recorded.header.causation_id, *causation);
            assert_eq!(recorded.header.correlation_id, fixture_uuid(command));
            assert_eq!(recorded.header.actor, human(who).actor);
            assert_eq!(recorded.header.recorded_at, NOW_MICROS);
            assert_eq!(recorded.header.schema_version, 1);
            assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
            assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
        }
    }
    fn answer_fields(hasher: &mut Sha256, question: u64, quote: &str, speaker: &str, channel: u8) {
        hasher.update(TOPIC.as_bytes());
        hasher.update(question.to_be_bytes());
        lp(hasher, quote);
        lp(hasher, speaker);
        hasher.update([channel]);
        hasher.update(SAID_ON.to_be_bytes());
    }
    /// Entry 1's digest, unchanged for an unmarked answer.
    fn unmarked_digest(question: u64, quote: &str, speaker: &str, channel: u8) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"client-answer-v1");
        answer_fields(&mut hasher, question, quote, speaker, channel);
        hasher.finalize().into()
    }
    /// The marked digest: entry 1's fields, then the marks in request order.
    fn marked_digest(
        question: u64,
        quote: &str,
        speaker: &str,
        channel: u8,
        marks: &[ClientContextMark],
    ) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"client-answer-v2");
        answer_fields(&mut hasher, question, quote, speaker, channel);
        hasher.update((marks.len() as u64).to_be_bytes());
        for mark in marks {
            match mark {
                ClientContextMark::Claim { id, version } => {
                    hasher.update([0u8]);
                    hasher.update(id.as_bytes());
                    hasher.update(version.to_be_bytes());
                }
                ClientContextMark::Invariant { id, version } => {
                    hasher.update([1u8]);
                    hasher.update(id.as_bytes());
                    hasher.update(version.to_be_bytes());
                }
                ClientContextMark::Decision { version } => {
                    hasher.update([2u8]);
                    hasher.update(version.to_be_bytes());
                }
            }
        }
        hasher.finalize().into()
    }
    /// Synthetic handles keep names independent of the backend's account
    /// rows; `pinned` hands a command the snapshot taken before a competing
    /// commit. No production port is added.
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
    /// Records every candidate batch. With `capture` it commits nothing and
    /// reports the backend unavailable, so a fault can then be injected on
    /// exactly the batch the real command assembled.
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
    /// One client answer as the request carries it, with its marks in
    /// request order.
    struct Answer<'a> {
        question: u64,
        quote: &'a str,
        speaker: &'a str,
        channel: ClientChannel,
        changes: Vec<ClientContextMark>,
    }
    /// The real relay and execution commands and the S-09 and official
    /// reads, all over the named workbench.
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
        /// The owner registers an irreversible execution under official v1,
        /// with its own ids so the relay ids stay fixed.
        async fn register(
            &self,
            ids: &FakeId,
            command: u128,
        ) -> Result<ExecutionReceipt, WorkbenchError> {
            let reads = self.named(None);
            register_execution(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.owner),
                RegisterExecutionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    official_version: 1,
                    name: "Roll out the pilot".into(),
                    description: "Switch every team to written decisions".into(),
                    assignee: OWNER_HANDLE.into(),
                    reversibility: Reversibility::Irreversible,
                },
            )
            .await
        }
        async fn pose(&self, command: u128) -> Result<ClientRelayReceipt, WorkbenchError> {
            let reads = self.named(None);
            pose_client_question(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.member),
                PoseClientQuestionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    question: QUESTION.into(),
                },
            )
            .await
        }
        async fn answer(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            who: Uuid,
            command: u128,
            answer: Answer<'_>,
        ) -> Result<ClientRelayReceipt, WorkbenchError> {
            let reads = self.named(pinned);
            record_client_answer(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                RecordClientAnswerRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    question: answer.question,
                    quote: answer.quote.into(),
                    speaker: answer.speaker.into(),
                    channel: answer.channel,
                    source_time_micros: SAID_ON,
                    changes: answer.changes,
                },
            )
            .await
        }
        fn impact(&self) -> ImpactReviewService {
            ImpactReviewService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
        }
        fn official(&self) -> OfficialContentService {
            OfficialContentService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
        }
    }
    /// The first marked answer: the member marks the decision and claim A,
    /// in mixed request order.
    fn marked_answer() -> Answer<'static> {
        Answer {
            question: 1,
            quote: QUOTE_ONE,
            speaker: SPEAKER_ONE,
            channel: ClientChannel::Meeting,
            changes: vec![
                ClientContextMark::Decision { version: 1 },
                ClientContextMark::Claim {
                    id: CLAIM_A,
                    version: 1,
                },
            ],
        }
    }
    fn marking(changes: Vec<ClientContextMark>) -> Answer<'static> {
        Answer {
            question: 1,
            quote: QUOTE_THREE,
            speaker: SPEAKER_TWO,
            channel: ClientChannel::Message,
            changes,
        }
    }
    /// Raw fixture at topic version 4 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates only itself,
    /// proposes invariant I, records claims A and B, proposes wording v1,
    /// agrees, and officializes version 1.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x6A350,
            &[
                (TOPIC, 0, 4),
                (CLAIM_A, 0, 1),
                (CLAIM_B, 0, 1),
                (decision, 0, 1),
                (OWNER_AGREE, 0, 1),
                (official_stream_id(TOPIC), 0, 1),
            ],
        );
        seed.content_writes = [
            "Client context pilot",
            "Decide the pilot",
            "Owns the pilot",
            CLAIM_A_BODY,
            CLAIM_B_BODY,
            "Every decision stays written",
            "The team charter",
            "Every pilot team",
            WORDING,
            "Agreed on the pilot",
        ]
        .into_iter()
        .enumerate()
        .map(|(counter, body)| ContentWrite {
            reference: reference(counter as u128),
            body: body.into(),
        })
        .collect();
        let claim = |claim_id: Uuid, body: ContentRef| crate::ClaimRecorded {
            proposal_origin: None,
            schema_version: 1,
            claim_id,
            topic_id: TOPIC,
            body,
            form: crate::ContributionForm::Claim,
            state: crate::EpistemicState::Uncertainty,
            evidence: vec![],
            condition: None,
            scope: None,
            review_result: None,
            contributor: owner,
            interprets: None,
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
                DomainEvent::TopicInvariantProposed(crate::TopicInvariantProposed {
                    schema_version: 1,
                    topic_id: TOPIC,
                    invariant_id: INVARIANT,
                    statement: reference(5),
                    source: reference(6),
                    applicability: reference(7),
                    proposed_by: owner,
                }),
                DomainEvent::ClaimRecorded(claim(CLAIM_A, reference(3))),
                DomainEvent::ClaimRecorded(claim(CLAIM_B, reference(4))),
                DomainEvent::DecisionProposed(crate::DecisionProposed {
                    schema_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    topic_version: 4,
                    wording: reference(8),
                    conditions: None,
                    uncertainty: None,
                    proposed_by: owner,
                    premises: None,
                }),
                DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
                    schema_version: 1,
                    statement_id: OWNER_AGREE,
                    decision_id: decision,
                    topic_id: TOPIC,
                    member: owner,
                    wording_version: 1,
                    topic_version: 4,
                    position: crate::DecisionPosition::Agree,
                    reason: reference(9),
                    audience: crate::StatementAudience::Holder,
                }),
                DomainEvent::DecisionOfficialized(DecisionOfficialized {
                    schema_version: 1,
                    official_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    wording_version: 1,
                    topic_version: 4,
                    wording: reference(8),
                    conditions: None,
                    uncertainty: None,
                    agreements: vec![OfficialAgreement {
                        member: owner,
                        statement_id: OWNER_AGREE,
                    }],
                    officialized_by: owner,
                }),
            ],
        );
        p.commit
            .commit(seed)
            .await
            .expect("client_relay_context: seed");
    }
    /// A raw review of `claim` at its stream `version`, keeping its state;
    /// it changes no topic, relay or decision stream.
    async fn review(p: &PersistencePorts, owner: Uuid, identity: u128, claim: Uuid, version: u64) {
        let mut raw = batch(owner, identity, &[(claim, version, 1)]);
        raw.content_writes = vec![ContentWrite {
            reference: reference(identity - 0x6A360 + 16),
            body: "Reviewed with the client team".into(),
        }];
        officialization_events(
            &mut raw,
            vec![DomainEvent::ClaimReviewed(crate::ClaimReviewed {
                schema_version: 1,
                claim_id: claim,
                topic_id: TOPIC,
                state: crate::EpistemicState::Uncertainty,
                evidence: vec![],
                condition: None,
                result: reference(identity - 0x6A360 + 16),
                reviewer: owner,
                interprets: None,
            })],
        );
        p.commit
            .commit(raw)
            .await
            .expect("client_relay_context: competing review");
    }
    /// A fault at `stage` leaves nothing of `candidate`: every declared stream
    /// stays at its declared version, with no content or receipt; the same
    /// batch then commits once and its retry returns the same receipt.
    async fn rolled_back(
        h: &impl PersistenceHarness,
        p: &PersistencePorts,
        candidate: &CommitBatch,
        stage: CommitStage,
    ) {
        let before = replay(p, "client_relay_context: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "client_relay_context fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "client_relay_context: rollback").await.events,
            before.events,
            "client_relay_context fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "client_relay_context fault_{stage:?}: no partial stream"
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
            "client_relay_context fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("client_relay_context: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("client_relay_context: retry"),
            receipt
        );
    }

    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let executions = crate::execution_stream_id(TOPIC);
    let relay = client_relay_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));

    // Official version 1 at topic version 4 with one irreversible execution;
    // claims A and B at v1, invariant I at v1; the owner is the only related
    // member. The member keeps question 1.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let official_event_id = p.reader.load_events(official).await.unwrap()[0]
        .header
        .event_id;
    let ids = FakeId::new(0x6A400, 0x6A400);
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
        .register(&FakeId::new(0x6A380, 0x6A380), 0x6A330)
        .await
        .expect("client_relay_context: register");
    let linked = p.reader.load_events(executions).await.unwrap();
    assert_eq!(linked.len(), 1);
    let DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(registered)) = &linked[0].event
    else {
        panic!("client_relay_context: registration");
    };
    let execution_id = registered.execution_id;
    let posed = commands
        .pose(0x6A331)
        .await
        .expect("client_relay_context: pose");
    assert_eq!(numbers(&posed), (1, None, None));
    let posed_events = p.reader.load_events(relay).await.unwrap();
    assert_eq!(posed_events.len(), 1);
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap().len(), 4);

    // The non-related member records the client's answer marking the
    // decision and claim A: the statement with its normalized marks, the
    // caused advance to topic version 5, the opening of reconsideration 1
    // and the halt of the irreversible execution, all in one batch that
    // declares exactly the judged streams.
    let marked = commands
        .answer(None, member, 0x6A332, marked_answer())
        .await
        .expect("client_relay_context: marked answer");
    assert_eq!(numbers(&marked), (1, Some(1), Some(5)));
    assert!(!marked.cursor.is_empty());
    let marked_batch = observed.last();
    assert_eq!(
        declarations(&marked_batch),
        [
            (TOPIC, 4),
            (relay, 1),
            (CLAIM_A, 1),
            (decision, 1),
            (official, 1),
            (executions, 1),
        ]
    );
    assert_eq!(
        written(&marked_batch),
        [
            (issued(0x6A402), QUOTE_ONE.to_owned()),
            (issued(0x6A403), SPEAKER_ONE.to_owned()),
        ]
    );
    assert_eq!(
        marked_batch.idempotency.key,
        IdempotencyKey {
            principal_id: member,
            command_type: "RecordClientAnswer".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x6A332),
        }
    );
    assert_eq!(
        marked_batch.idempotency.request_digest,
        marked_digest(1, QUOTE_ONE, SPEAKER_ONE, 0, &marked_answer().changes)
    );
    let statement_event_id = marked_batch.events[0].header.event_id;
    assert_headers(
        &marked_batch,
        member,
        0x6A332,
        &[
            (relay, fixture_uuid(0x6A332)),
            (TOPIC, statement_event_id),
            (official, statement_event_id),
            (executions, statement_event_id),
        ],
    );
    let first_recorded = ClientStatementRecorded {
        statement: 1,
        statement_id: Uuid::from_u128(0x6A401),
        topic_id: TOPIC,
        topic_version: 4,
        kind: ClientStatementKind::Answer { question: 1 },
        quote: issued(0x6A402),
        speaker: issued(0x6A403),
        channel: ClientChannel::Meeting,
        source_time_micros: SAID_ON,
        recorder: member,
        changes: Some(vec![
            ClientContextTarget::Claim {
                id: CLAIM_A,
                version: 1,
            },
            ClientContextTarget::Decision {
                id: decision,
                version: 1,
            },
        ]),
        supersedes: None,
    };
    let cause = crate::ChangeCause {
        kind: crate::ChangeCauseKind::ClientStatementRecorded,
        target: crate::ChangeTarget::ClientStatement {
            id: first_recorded.statement_id,
        },
        event_id: statement_event_id,
    };
    assert_eq!(
        context_cause(statement_event_id, &first_recorded),
        Some(cause.clone())
    );
    assert_eq!(
        marked_batch
            .events
            .iter()
            .map(|recorded| recorded.event.clone())
            .collect::<Vec<_>>(),
        vec![
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(
                first_recorded.clone()
            )),
            DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
                schema_version: 1,
                topic_id: TOPIC,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: member,
            }),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: TOPIC,
                    decision_id: decision,
                    official_version: 1,
                    official_event_id,
                    agreed_topic_version: 4,
                    topic_version: 5,
                    causes: vec![cause.clone()],
                }
            )),
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id,
                    topic_id: TOPIC,
                    topic_version: 5,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect: JudgmentRequestEffect::Halted,
                }
            )),
        ]
    );
    assert!(marked_batch
        .events
        .iter()
        .all(|recorded| recorded.header.event_id != first_recorded.statement_id));
    assert_eq!(
        p.reader.load_events(relay).await.unwrap(),
        [posed_events.clone(), marked_batch.events[..1].to_vec()].concat()
    );
    for (stream, stored, from, index) in
        [(TOPIC, 5, 4, 1), (official, 2, 1, 2), (executions, 2, 1, 3)]
    {
        let events = p.reader.load_events(stream).await.unwrap();
        assert_eq!(events.len(), stored);
        assert_eq!(
            events[from..],
            marked_batch.events[index..=index],
            "client_relay_context: stored reaction round-trips"
        );
    }
    for (stream, stored) in [(CLAIM_A, 1), (CLAIM_B, 1), (decision, 1), (OWNER_AGREE, 1)] {
        assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
    }
    let global = replay(&p, "client_relay_context: batch order").await;
    assert_eq!(
        global.events[global.events.len() - 4..]
            .iter()
            .map(|event| &event.recorded)
            .collect::<Vec<_>>(),
        marked_batch.events.iter().collect::<Vec<_>>(),
        "client_relay_context: one batch in its own order"
    );
    global.validate_gap_free().unwrap();
    for (reference, body) in [
        (&first_recorded.quote, QUOTE_ONE),
        (&first_recorded.speaker, SPEAKER_ONE),
    ] {
        assert_eq!(
            p.content.get(reference).await.unwrap().as_deref(),
            Some(body)
        );
    }
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, 5);
    let state = fold_client_relay(&snapshot).unwrap();
    assert_eq!(
        state
            .statements
            .iter()
            .map(|record| (record.event_id, record.recorded.clone()))
            .collect::<Vec<_>>(),
        [(statement_event_id, first_recorded.clone())]
    );
    let (_, reconsiderations) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &reconsiderations),
        OfficialAgreementState::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 5,
        }
    );

    // Every current member reads the same S-09 row (but its own
    // understanding check): the client statement cause with its verbatim
    // source and marks, claim A alone marked as changed, the decision impact
    // undetermined, reconsideration 1 opened by this change and the halted
    // execution; the official view lists the same cause sentence.
    let mut rows = Vec::new();
    for viewer in [owner, member] {
        let (review, _) = commands
            .impact()
            .read_reflected(viewer, TOPIC)
            .await
            .unwrap();
        let mut statement_rows = review
            .changes
            .into_iter()
            .filter(|change| {
                change
                    .kinds
                    .contains(&ImpactCauseKindWire::ClientStatementRecorded)
            })
            .collect::<Vec<_>>();
        assert_eq!(statement_rows.len(), 1);
        let mut row: ImpactChangeWire = statement_rows.remove(0);
        row.my_understanding = None;
        rows.push(row);
    }
    assert_eq!(
        rows[0], rows[1],
        "client_relay_context: every member reads the row alike"
    );
    let row = &rows[0];
    assert_eq!((row.topic_version, row.recorded_at_micros), (5, NOW_MICROS));
    assert_eq!(row.topic_versions, [5]);
    assert_eq!(row.kinds, [ImpactCauseKindWire::ClientStatementRecorded]);
    assert_eq!(
        row.causes,
        ["Client statement 1 (an answer to question 1) changes the existing context."]
    );
    assert_eq!(
        (&row.reason, &row.changed_by, row.material_id),
        (&None, &None, None)
    );
    assert_eq!(
        row.claims,
        [ImpactClaimWire {
            claim_id: CLAIM_A,
            claim: CLAIM_A_BODY.into(),
            state: "Uncertainty".into(),
            previous_state: None,
            role: ImpactClaimRoleWire::ChangedByClientStatement,
            review: ImpactClaimReviewWire::ReviewNeeded,
        }]
    );
    assert!(row.objections.is_empty());
    assert_eq!(
        row.client_statement,
        Some(ImpactClientStatementWire {
            statement: 1,
            question: Some(1),
            kind: ClientStatementKindWire::Answer,
            quote: QUOTE_ONE.into(),
            speaker: SPEAKER_ONE.into(),
            channel: ClientChannelWire::Meeting,
            source_time_micros: SAID_ON,
            recorder: MEMBER_HANDLE.into(),
            topic_version: 4,
            recorded_at_micros: NOW_MICROS,
            targets: vec![
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Claim,
                    version: 1,
                    text: CLAIM_A_BODY.into(),
                },
                ClientContextTargetWire {
                    kind: ClientContextTargetKindWire::Decision,
                    version: 1,
                    text: WORDING.into(),
                },
            ],
            revision: None,
        })
    );
    assert_eq!(row.scope_objection, None);
    assert_eq!(
        row.decision
            .as_ref()
            .map(|decision| (decision.wording_version, decision.determined)),
        Some((1, false))
    );
    assert_eq!(
        row.official
            .map(|official| (official.official_version, official.reconsideration)),
        Some((
            1,
            Some(ImpactReconsiderationWire {
                reconsideration: 1,
                opened_by_this_change: true,
            })
        ))
    );
    assert_eq!(
        row.executions
            .iter()
            .map(|execution| (
                execution.number,
                execution.state,
                execution.judgment_request.map(|request| (
                    request.reconsideration,
                    request.official_version,
                    request.effect,
                    request.topic_version
                ))
            ))
            .collect::<Vec<_>>(),
        [(
            1,
            ExecutionStateWire::Halted,
            Some((1, 1, JudgmentRequestEffectWire::Halted, 5))
        )]
    );
    let first_sentence = format!(
        "Client statement 1 recorded by {MEMBER_HANDLE} changed the existing context at Topic v5."
    );
    for viewer in [owner, member] {
        let (content, _) = commands
            .official()
            .official_content(viewer, TOPIC)
            .await
            .unwrap();
        assert_eq!(
            content.reconsiderations[0]
                .causes
                .iter()
                .map(|cause| (cause.topic_version, cause.text.as_str(), cause.opened))
                .collect::<Vec<_>>(),
            [(5, first_sentence.as_str(), true)]
        );
    }

    // The same command replays its receipt without a commit; the same
    // command id with other marks, or the same marks in another request
    // order, conflicts; a non-member, too many or duplicate marks, unknown,
    // wrong-kind or version-0 targets and stale versions are refused; none
    // of them attempts a commit.
    let batches = observed.count();
    let ledger = replay(&p, "client_relay_context: replay").await;
    assert_eq!(
        commands
            .answer(None, member, 0x6A332, marked_answer())
            .await
            .expect("client_relay_context: replay"),
        marked
    );
    for changes in [
        vec![ClientContextMark::Claim {
            id: CLAIM_A,
            version: 1,
        }],
        vec![
            ClientContextMark::Claim {
                id: CLAIM_A,
                version: 1,
            },
            ClientContextMark::Decision { version: 1 },
        ],
    ] {
        assert_eq!(
            commands
                .answer(
                    None,
                    member,
                    0x6A332,
                    Answer {
                        changes,
                        ..marked_answer()
                    },
                )
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Conflict)
        );
    }
    assert_eq!(
        commands
            .answer(None, OUTSIDER, 0x6A333, marked_answer())
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::NotFound)
    );
    let refused = [
        (
            (0..9)
                .map(|counter| ClientContextMark::Claim {
                    id: Uuid::from_u128(0x6A3E0 + counter),
                    version: 1,
                })
                .collect::<Vec<_>>(),
            invalid(ClientRelayError::TooManyContextTargets),
        ),
        (
            vec![
                ClientContextMark::Claim {
                    id: CLAIM_A,
                    version: 1,
                },
                ClientContextMark::Claim {
                    id: CLAIM_A,
                    version: 1,
                },
            ],
            invalid(ClientRelayError::DuplicateContextTarget),
        ),
        (
            vec![ClientContextMark::Claim {
                id: RANDOM,
                version: 1,
            }],
            invalid(ClientRelayError::NoSuchContextTarget),
        ),
        (
            vec![ClientContextMark::Claim {
                id: INVARIANT,
                version: 1,
            }],
            invalid(ClientRelayError::NoSuchContextTarget),
        ),
        (
            vec![ClientContextMark::Invariant {
                id: CLAIM_A,
                version: 1,
            }],
            invalid(ClientRelayError::NoSuchContextTarget),
        ),
        (
            vec![ClientContextMark::Decision { version: 0 }],
            invalid(ClientRelayError::NoSuchContextTarget),
        ),
        (
            vec![ClientContextMark::Decision { version: 2 }],
            Err(WorkbenchError::Conflict),
        ),
        (
            vec![ClientContextMark::Invariant {
                id: INVARIANT,
                version: 2,
            }],
            Err(WorkbenchError::Conflict),
        ),
    ];
    for (command, (changes, expected)) in (0x6A334..).zip(refused) {
        assert_eq!(
            commands
                .answer(None, member, command, marking(changes))
                .await
                .map(|receipt| numbers(&receipt)),
            expected,
            "client_relay_context: refused marks"
        );
    }
    assert_eq!(
        observed.count(),
        batches,
        "client_relay_context: no commit attempted"
    );
    assert_eq!(
        replay(&p, "client_relay_context: replay").await.events,
        ledger.events
    );

    // An unmarked answer is entry 1's batch: the relay statement only, the
    // topic and relay streams declared, entry 1's digest, no context
    // version; the topic, official, execution, claim and decision streams
    // keep their versions.
    let unmarked = commands
        .answer(
            None,
            member,
            0x6A340,
            Answer {
                question: 1,
                quote: QUOTE_TWO,
                speaker: SPEAKER_TWO,
                channel: ClientChannel::Call,
                changes: vec![],
            },
        )
        .await
        .expect("client_relay_context: unmarked answer");
    assert_eq!(numbers(&unmarked), (1, Some(2), None));
    let unmarked_batch = observed.last();
    assert_eq!(declarations(&unmarked_batch), [(TOPIC, 5), (relay, 2)]);
    assert_eq!(
        unmarked_batch.idempotency.request_digest,
        unmarked_digest(1, QUOTE_TWO, SPEAKER_TWO, 1)
    );
    assert_headers(
        &unmarked_batch,
        member,
        0x6A340,
        &[(relay, fixture_uuid(0x6A340))],
    );
    assert_eq!(unmarked_batch.content_writes.len(), 2);
    let unmarked_recorded = recorded_statement(&unmarked_batch.events[0]);
    assert_eq!(
        (
            unmarked_recorded.statement,
            unmarked_recorded.topic_version,
            &unmarked_recorded.changes
        ),
        (2, 5, &None)
    );
    assert_eq!(
        context_cause(unmarked_batch.events[0].header.event_id, unmarked_recorded),
        None
    );
    for (stream, stored) in [
        (relay, 3),
        (TOPIC, 5),
        (official, 2),
        (executions, 2),
        (CLAIM_A, 1),
        (decision, 1),
    ] {
        assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
    }

    // A marked answer judged on a snapshot taken before claim A was reviewed
    // conflicts on A's stream and writes nothing; retried on fresh facts its
    // v1 mark is stale and nothing is attempted.
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    review(&p, owner, 0x6A360, CLAIM_A, 1).await;
    let before = replay(&p, "client_relay_context: claim conflict").await;
    let mark_a = |version: u64| {
        marking(vec![ClientContextMark::Claim {
            id: CLAIM_A,
            version,
        }])
    };
    assert_eq!(
        commands
            .answer(Some(pinned), member, 0x6A341, mark_a(1))
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(
        declarations(&failed),
        [(TOPIC, 5), (relay, 3), (CLAIM_A, 1), (official, 2)]
    );
    assert_eq!(failed.events.len(), 2);
    assert_eq!(
        replay(&p, "client_relay_context: claim conflict")
            .await
            .events,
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
    let batches = observed.count();
    assert_eq!(
        commands
            .answer(None, member, 0x6A341, mark_a(1))
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(observed.count(), batches);

    // A marked answer judged before an unmarked claim B was reviewed
    // commits: B's stream is not declared. Reconsideration 1 is already
    // open, so the batch adds only the statement and the caused advance,
    // and the cause joins reconsideration 1.
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    review(&p, owner, 0x6A361, CLAIM_B, 1).await;
    let joined = commands
        .answer(Some(pinned), member, 0x6A342, mark_a(2))
        .await
        .expect("client_relay_context: unrelated review");
    assert_eq!(numbers(&joined), (1, Some(3), Some(6)));
    let joined_batch = observed.last();
    assert_eq!(
        declarations(&joined_batch),
        [(TOPIC, 5), (relay, 3), (CLAIM_A, 2), (official, 2)]
    );
    assert_eq!(
        joined_batch.idempotency.request_digest,
        marked_digest(1, QUOTE_THREE, SPEAKER_TWO, 3, &mark_a(2).changes)
    );
    let joined_event_id = joined_batch.events[0].header.event_id;
    assert_headers(
        &joined_batch,
        member,
        0x6A342,
        &[(relay, fixture_uuid(0x6A342)), (TOPIC, joined_event_id)],
    );
    let joined_recorded = recorded_statement(&joined_batch.events[0]).clone();
    assert_eq!(
        (
            joined_recorded.statement,
            joined_recorded.topic_version,
            joined_recorded.recorder,
            &joined_recorded.changes
        ),
        (
            3,
            5,
            member,
            &Some(vec![ClientContextTarget::Claim {
                id: CLAIM_A,
                version: 2,
            }])
        )
    );
    assert_eq!(
        joined_batch.events[1].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: None,
            material_version: None,
            cause: context_cause(joined_event_id, &joined_recorded),
            advanced_by: member,
        })
    );
    for (stream, stored) in [
        (relay, 4),
        (TOPIC, 6),
        (official, 2),
        (executions, 2),
        (CLAIM_A, 2),
        (CLAIM_B, 2),
        (decision, 1),
    ] {
        assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
    }
    let joined_sentence = format!(
        "Client statement 3 recorded by {MEMBER_HANDLE} changed the existing context at Topic v6."
    );
    for viewer in [owner, member] {
        let (content, _) = commands
            .official()
            .official_content(viewer, TOPIC)
            .await
            .unwrap();
        assert_eq!(content.reconsiderations.len(), 1);
        assert_eq!(
            content.reconsiderations[0]
                .causes
                .iter()
                .map(|cause| (cause.topic_version, cause.text.as_str(), cause.opened))
                .collect::<Vec<_>>(),
            [
                (5, first_sentence.as_str(), true),
                (6, joined_sentence.as_str(), false)
            ]
        );
    }
    replay(&p, "client_relay_context: gap free")
        .await
        .validate_gap_free()
        .unwrap();

    // Every fault rolls back the whole marked batch (six declared streams),
    // content and receipt included; the recovered command replays the
    // receipt with its context topic version.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x6A400, 0x6A400);
        let live = ObservedCommit::new(p.commit.clone(), false);
        let committing = Commands {
            p: &p,
            commit: &live,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        committing
            .register(&FakeId::new(0x6A380, 0x6A380), 0x6A370)
            .await
            .expect("client_relay_context: fault fixture");
        committing
            .pose(0x6A371)
            .await
            .expect("client_relay_context: fault question");
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let capturing = Commands {
            p: &p,
            commit: &capture,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        assert_eq!(
            capturing
                .answer(None, member, 0x6A372, marked_answer())
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let answer = capture.last();
        assert_eq!((answer.events.len(), answer.content_writes.len()), (4, 2));
        assert_eq!(
            declarations(&answer),
            [
                (TOPIC, 4),
                (relay, 1),
                (CLAIM_A, 1),
                (decision, 1),
                (official, 1),
                (executions, 1),
            ]
        );
        assert!(matches!(
            &answer.events[3].event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(event))
                if event.effect == JudgmentRequestEffect::Halted
        ));
        rolled_back(h, &p, &answer, stage).await;
        for (stream, stored) in [
            (relay, 2),
            (TOPIC, 5),
            (official, 2),
            (executions, 2),
            (CLAIM_A, 1),
            (decision, 1),
        ] {
            assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
        }
        let batches = live.count();
        assert_eq!(
            committing
                .answer(None, member, 0x6A372, marked_answer())
                .await
                .map(|receipt| numbers(&receipt)),
            Ok((1, Some(1), Some(5)))
        );
        assert_eq!(live.count(), batches, "client_relay_context: replayed");
        replay(&p, "client_relay_context: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "client_relay_context: marked_batch normalized caused_advance reconsideration_opened execution_halted impact_alike official_cause replay digest_conflict refused unmarked_unchanged claim_conflict unrelated_claim_commits cause_joins rollback\n",
    );
}
