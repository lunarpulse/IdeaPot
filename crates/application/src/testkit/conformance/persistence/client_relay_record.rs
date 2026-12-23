// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 6 client question relay and no response persistence scenario.

use super::officialization::officialization_events;
use super::*;

/// Epic 6 entry 6: a member records that a kept question was relayed to the
/// client and another records that the client did not respond to its latest
/// relay. Both are nested arms of the one client relay stream, attributed to
/// the topic workbench, and never touch the topic, decision or statement
/// streams. Replays, a mismatched retry, an unrelayed question, a second no
/// response to one relay, a stale relay number, a non-member, a no response
/// after an answer, a relay write or a removal committed after the judged
/// snapshot and every commit fault behave the same on every backend, and
/// every current member reads the same S-11 with the relay history.
pub(super) async fn client_relay_record(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::decision_stream_id;
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        client_relay_stream_id, fold_client_relay, pose_client_question, record_client_answer,
        record_client_no_response, record_client_question_relayed, ClientChannel,
        ClientNoResponseReceipt, ClientNoResponseRecorded, ClientQuestionRelayed,
        ClientQuestionRelayedReceipt, ClientQuestionStatus, ClientRelayError, ClientRelayEvent,
        ClientRelayReceipt, ClientRelayService, ClientStatementKind, PoseClientQuestionRequest,
        RecordClientAnswerRequest, RecordClientNoResponseRequest,
        RecordClientQuestionRelayedRequest, TopicCommandPorts,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{
        ClientAnswerWire, ClientChannelWire, ClientNoResponseWire, ClientQuestionRelayWire,
        ClientQuestionStatusWire, ClientQuestionWire, ClientRelayWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x6A600);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x6A610);
    const OUTSIDER: Uuid = Uuid::from_u128(0x6A6FF);
    const MISSING_TOPIC: Uuid = Uuid::from_u128(0x6A6FE);
    const OWNER_HANDLE: &str = "record_owner";
    const MEMBER_HANDLE: &str = "record_member";
    const QUESTION_ONE: &str = "Did the pilot reach your teams?";
    const QUESTION_TWO: &str = "Who signs off the rollout?";
    const REASON: &str = "No reply after two reminders.\nThe client PM is away.";
    const OTHER_REASON: &str = "Another reason";
    const QUOTE: &str = "The pilot reached two of our teams.";
    const SPEAKER: &str = "Mr. Lee, client lead";
    /// 2025-11-03 00:00 UTC, before the fixed clock.
    const RELAYED_ON: i64 = 1_762_128_000_000_000;
    /// 2025-11-04 00:00 UTC, the fixed clock's day.
    const CHECKED_ON: i64 = 1_762_214_400_000_000;
    const NOW_MILLIS: i64 = 1_762_300_000_000;
    const NOW_MICROS: i64 = NOW_MILLIS * 1_000;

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
            content_id: Uuid::from_u128(0x6A620 + counter),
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
    fn relay_event(recorded: &RecordedDomainEvent) -> &ClientRelayEvent {
        match &recorded.event {
            DomainEvent::ClientRelay(event) => event,
            other => panic!("client_relay_record: not a client relay event: {other:?}"),
        }
    }
    fn relayed_numbers(receipt: &ClientQuestionRelayedReceipt) -> (u64, u64) {
        (receipt.question, receipt.relay)
    }
    fn no_response_numbers(receipt: &ClientNoResponseReceipt) -> (u64, u64) {
        (receipt.question, receipt.no_response)
    }
    /// The one event of a relay command: on the relay stream, caused and
    /// correlated by the command key, the principal as actor, its canonical
    /// payload, attributed to the topic.
    fn assert_header(candidate: &CommitBatch, who: Uuid, command: u128) {
        assert!(candidate.topic_guard.is_none());
        assert_eq!(candidate.events.len(), 1);
        let recorded = &candidate.events[0];
        assert_eq!(recorded.header.stream_id, client_relay_stream_id(TOPIC));
        assert_eq!(recorded.header.causation_id, fixture_uuid(command));
        assert_eq!(recorded.header.correlation_id, fixture_uuid(command));
        assert_eq!(recorded.header.actor, human(who).actor);
        assert_eq!(recorded.header.recorded_at, NOW_MICROS);
        assert_eq!(recorded.header.schema_version, 1);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
        assert_eq!(relay_event(recorded).topic_id(), TOPIC);
    }
    fn assert_key(candidate: &CommitBatch, who: Uuid, command_type: &str, command: u128) {
        assert_eq!(
            candidate.idempotency.key,
            IdempotencyKey {
                principal_id: who,
                command_type: command_type.into(),
                scope_marker: TOPIC.to_string(),
                key: fixture_uuid(command),
            }
        );
    }
    fn relay_digest(question: u64, channel: u8, relayed_on: i64) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"client-question-relayed-v1");
        hasher.update(TOPIC.as_bytes());
        hasher.update(question.to_be_bytes());
        hasher.update([channel]);
        hasher.update(relayed_on.to_be_bytes());
        hasher.finalize().into()
    }
    fn no_response_digest(question: u64, relay: u64, checked_on: i64, reason: &str) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"client-no-response-v1");
        hasher.update(TOPIC.as_bytes());
        hasher.update(question.to_be_bytes());
        hasher.update(relay.to_be_bytes());
        hasher.update(checked_on.to_be_bytes());
        hasher.update((reason.len() as u64).to_be_bytes());
        hasher.update(reason.as_bytes());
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
    /// One relay as the request carries it.
    struct Relay {
        question: u64,
        channel: ClientChannel,
        relayed_on: i64,
    }
    /// One no response as the request carries it (untrimmed reason).
    struct NoResponse<'a> {
        question: u64,
        relay: u64,
        checked_on: i64,
        reason: &'a str,
    }
    /// The real relay commands and the S-11 read, all over the named
    /// workbench.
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
        async fn pose(
            &self,
            who: Uuid,
            command: u128,
            question: &str,
        ) -> Result<ClientRelayReceipt, WorkbenchError> {
            let reads = self.named(None);
            pose_client_question(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                PoseClientQuestionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    question: question.into(),
                },
            )
            .await
        }
        async fn answer(
            &self,
            who: Uuid,
            command: u128,
            question: u64,
        ) -> Result<ClientRelayReceipt, WorkbenchError> {
            let reads = self.named(None);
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
                    question,
                    quote: QUOTE.into(),
                    speaker: SPEAKER.into(),
                    channel: ClientChannel::Call,
                    source_time_micros: CHECKED_ON,
                    changes: vec![],
                },
            )
            .await
        }
        async fn relay(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            who: Uuid,
            command: u128,
            relay: Relay,
        ) -> Result<ClientQuestionRelayedReceipt, WorkbenchError> {
            let reads = self.named(pinned);
            record_client_question_relayed(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                RecordClientQuestionRelayedRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    question: relay.question,
                    channel: relay.channel,
                    relayed_on_micros: relay.relayed_on,
                },
            )
            .await
        }
        async fn no_response(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            who: Uuid,
            command: u128,
            no_response: NoResponse<'_>,
        ) -> Result<ClientNoResponseReceipt, WorkbenchError> {
            let reads = self.named(pinned);
            record_client_no_response(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                RecordClientNoResponseRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    question: no_response.question,
                    relay: no_response.relay,
                    checked_on_micros: no_response.checked_on,
                    reason: no_response.reason.into(),
                },
            )
            .await
        }
        fn service(&self) -> ClientRelayService {
            ClientRelayService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
        }
        /// Every question's number and status as the owner reads S-11.
        async fn statuses(&self) -> Vec<(u64, ClientQuestionStatusWire)> {
            self.service()
                .read_reflected(self.owner, TOPIC)
                .await
                .unwrap()
                .0
                .questions
                .iter()
                .map(|question| (question.question, question.status))
                .collect()
        }
        async fn state(&self) -> crate::ClientRelayState {
            fold_client_relay(
                &self
                    .p
                    .workbench
                    .workbench_snapshot(TOPIC)
                    .await
                    .unwrap()
                    .unwrap(),
            )
            .unwrap()
        }
    }
    /// Raw fixture at topic version 3 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates only itself,
    /// proposes wording v1 and agrees to it.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x6A650,
            &[(TOPIC, 0, 3), (decision, 0, 1), (OWNER_AGREE, 0, 1)],
        );
        seed.content_writes = [
            "Client relay record pilot",
            "Decide the pilot",
            "Owns the pilot",
            "Adopt a written-decision pilot",
            "Agreed on the pilot",
        ]
        .into_iter()
        .enumerate()
        .map(|(counter, body)| ContentWrite {
            reference: reference(counter as u128),
            body: body.into(),
        })
        .collect();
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
                DomainEvent::DecisionProposed(crate::DecisionProposed {
                    schema_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    topic_version: 3,
                    wording: reference(3),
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
                    topic_version: 3,
                    position: crate::DecisionPosition::Agree,
                    reason: reference(4),
                    audience: crate::StatementAudience::Holder,
                }),
            ],
        );
        p.commit
            .commit(seed)
            .await
            .expect("client_relay_record: seed");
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
        let before = replay(p, "client_relay_record: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "client_relay_record fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "client_relay_record: rollback").await.events,
            before.events,
            "client_relay_record fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "client_relay_record fault_{stage:?}: no partial stream"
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
            "client_relay_record fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("client_relay_record: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("client_relay_record: retry"),
            receipt
        );
    }
    /// A refused command attempted no commit and left the ledger as it was.
    async fn nothing_written(
        p: &PersistencePorts,
        observed: &ObservedCommit,
        batches: usize,
        ledger: &ReplayBatch,
        label: &str,
    ) {
        assert_eq!(observed.count(), batches, "{label}: no commit attempted");
        assert_eq!(
            replay(p, "client_relay_record: refused").await.events,
            ledger.events,
            "{label}: nothing written"
        );
    }

    let decision = decision_stream_id(TOPIC);
    let relay_stream = client_relay_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));

    // Topic version 3, the owner the only related member; nothing on the
    // relay stream yet.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let seeded = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(seeded.access.facts.version, 3);
    let topic_events = p.reader.load_events(TOPIC).await.unwrap();
    let decision_events = p.reader.load_events(decision).await.unwrap();
    let statement_events = p.reader.load_events(OWNER_AGREE).await.unwrap();
    assert_eq!(
        (
            topic_events.len(),
            decision_events.len(),
            statement_events.len()
        ),
        (3, 1, 1)
    );
    assert!(p.reader.load_events(relay_stream).await.unwrap().is_empty());
    let ids = FakeId::new(0x6A700, 0x6A700);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };

    // The member keeps questions 1 and 2.
    let first_question = commands
        .pose(member, 0x6A631, QUESTION_ONE)
        .await
        .expect("client_relay_record: question 1");
    assert_eq!(
        (first_question.question, first_question.statement),
        (1, None)
    );
    let first_posed_batch = observed.last();
    let second_question = commands
        .pose(member, 0x6A632, QUESTION_TWO)
        .await
        .expect("client_relay_record: question 2");
    assert_eq!(
        (second_question.question, second_question.statement),
        (2, None)
    );
    let second_posed_batch = observed.last();
    assert_eq!(
        commands.statuses().await,
        [
            (2, ClientQuestionStatusWire::NoAnswerRecorded),
            (1, ClientQuestionStatusWire::NoAnswerRecorded),
        ]
    );

    // The owner records that question 1 was relayed by email: one event on
    // the relay stream, no content, judged at topic version 3; the topic
    // stream is declared but not written.
    let first_relay = Relay {
        question: 1,
        channel: ClientChannel::Email,
        relayed_on: RELAYED_ON,
    };
    let relayed = commands
        .relay(None, owner, 0x6A633, first_relay)
        .await
        .expect("client_relay_record: relay");
    assert_eq!(relayed_numbers(&relayed), (1, 1));
    assert!(!relayed.cursor.is_empty());
    let relayed_batch = observed.last();
    assert_eq!(
        declarations(&relayed_batch),
        [(TOPIC, 3), (relay_stream, 2)].into()
    );
    assert!(written(&relayed_batch).is_empty());
    assert_key(
        &relayed_batch,
        owner,
        "RecordClientQuestionRelayed",
        0x6A633,
    );
    assert_eq!(
        relayed_batch.idempotency.request_digest,
        relay_digest(1, 2, RELAYED_ON)
    );
    let first_relayed = ClientQuestionRelayed {
        relay: 1,
        question: 1,
        topic_id: TOPIC,
        topic_version: 3,
        channel: ClientChannel::Email,
        relayed_on_micros: RELAYED_ON,
        relayer: owner,
    };
    assert_eq!(
        relay_event(&relayed_batch.events[0]),
        &ClientRelayEvent::ClientQuestionRelayed(first_relayed.clone())
    );
    assert_header(&relayed_batch, owner, 0x6A633);
    assert_eq!(
        p.reader.load_events(relay_stream).await.unwrap().last(),
        relayed_batch.events.last()
    );
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    assert_eq!(
        commands.state().await.question_status(1),
        Some(ClientQuestionStatus::Relayed)
    );

    // The member records that the client did not respond to relay 1: one
    // event, the trimmed reason as the one body.
    let no_response_one = || NoResponse {
        question: 1,
        relay: 1,
        checked_on: CHECKED_ON,
        reason: "  No reply after two reminders.\nThe client PM is away.\n ",
    };
    let recorded = commands
        .no_response(None, member, 0x6A634, no_response_one())
        .await
        .expect("client_relay_record: no response");
    assert_eq!(no_response_numbers(&recorded), (1, 1));
    assert!(!recorded.cursor.is_empty());
    let recorded_batch = observed.last();
    assert_eq!(
        declarations(&recorded_batch),
        [(TOPIC, 3), (relay_stream, 3)].into()
    );
    assert_eq!(
        written(&recorded_batch),
        [(issued(0x6A702), REASON.to_owned())]
    );
    assert_key(&recorded_batch, member, "RecordClientNoResponse", 0x6A634);
    assert_eq!(
        recorded_batch.idempotency.request_digest,
        no_response_digest(1, 1, CHECKED_ON, REASON)
    );
    let first_no_response = ClientNoResponseRecorded {
        no_response: 1,
        question: 1,
        relay: 1,
        topic_id: TOPIC,
        topic_version: 3,
        checked_on_micros: CHECKED_ON,
        reason: issued(0x6A702),
        recorder: member,
    };
    assert_eq!(
        relay_event(&recorded_batch.events[0]),
        &ClientRelayEvent::ClientNoResponseRecorded(first_no_response.clone())
    );
    assert_header(&recorded_batch, member, 0x6A634);
    assert_eq!(
        p.reader.load_events(relay_stream).await.unwrap(),
        [
            first_posed_batch.events.clone(),
            second_posed_batch.events.clone(),
            relayed_batch.events.clone(),
            recorded_batch.events.clone(),
        ]
        .concat()
    );
    assert_eq!(
        p.content.get(&issued(0x6A702)).await.unwrap().as_deref(),
        Some(REASON)
    );
    assert_eq!(
        commands.statuses().await,
        [
            (2, ClientQuestionStatusWire::NoAnswerRecorded),
            (1, ClientQuestionStatusWire::NoResponseRecorded),
        ]
    );

    // The same commands replay their receipts without a commit; the same
    // command ids with other input conflict; an unrelayed question, a
    // second no response to relay 1 and a non-member are refused; none of
    // them attempts a commit.
    let batches = observed.count();
    let ledger = replay(&p, "client_relay_record: replay").await;
    assert_eq!(
        commands
            .relay(
                None,
                owner,
                0x6A633,
                Relay {
                    question: 1,
                    channel: ClientChannel::Email,
                    relayed_on: RELAYED_ON,
                },
            )
            .await
            .expect("client_relay_record: relay replay"),
        relayed
    );
    assert_eq!(
        commands
            .no_response(None, member, 0x6A634, no_response_one())
            .await
            .expect("client_relay_record: no response replay"),
        recorded
    );
    assert_eq!(
        commands
            .relay(
                None,
                owner,
                0x6A633,
                Relay {
                    question: 1,
                    channel: ClientChannel::Call,
                    relayed_on: RELAYED_ON,
                },
            )
            .await
            .map(|receipt| relayed_numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        commands
            .no_response(
                None,
                member,
                0x6A634,
                NoResponse {
                    reason: OTHER_REASON,
                    ..no_response_one()
                },
            )
            .await
            .map(|receipt| no_response_numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        commands
            .no_response(
                None,
                owner,
                0x6A635,
                NoResponse {
                    question: 2,
                    ..no_response_one()
                },
            )
            .await
            .map(|receipt| no_response_numbers(&receipt)),
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&ClientRelayError::NotRelayed)
        ))
    );
    assert_eq!(
        commands
            .no_response(None, owner, 0x6A636, no_response_one())
            .await
            .map(|receipt| no_response_numbers(&receipt)),
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&ClientRelayError::NoResponseAlreadyRecorded)
        ))
    );
    assert_eq!(
        commands
            .relay(
                None,
                OUTSIDER,
                0x6A637,
                Relay {
                    question: 1,
                    channel: ClientChannel::Email,
                    relayed_on: RELAYED_ON,
                },
            )
            .await
            .map(|receipt| relayed_numbers(&receipt)),
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        commands
            .no_response(None, OUTSIDER, 0x6A638, no_response_one())
            .await
            .map(|receipt| no_response_numbers(&receipt)),
        Err(WorkbenchError::NotFound)
    );
    nothing_written(
        &p,
        &observed,
        batches,
        &ledger,
        "client_relay_record: replay and refusals",
    )
    .await;

    // The member relays question 1 again (relay 2): question 1 is relayed
    // again and its no response stays with relay 1. A no response to the
    // stale relay 1 conflicts without a commit.
    let second_relayed = commands
        .relay(
            None,
            member,
            0x6A639,
            Relay {
                question: 1,
                channel: ClientChannel::Meeting,
                relayed_on: CHECKED_ON,
            },
        )
        .await
        .expect("client_relay_record: relay 2");
    assert_eq!(relayed_numbers(&second_relayed), (1, 2));
    let second_relayed_batch = observed.last();
    assert_eq!(
        declarations(&second_relayed_batch),
        [(TOPIC, 3), (relay_stream, 4)].into()
    );
    assert!(written(&second_relayed_batch).is_empty());
    assert_eq!(
        second_relayed_batch.idempotency.request_digest,
        relay_digest(1, 0, CHECKED_ON)
    );
    assert_header(&second_relayed_batch, member, 0x6A639);
    assert_eq!(
        commands.statuses().await,
        [
            (2, ClientQuestionStatusWire::NoAnswerRecorded),
            (1, ClientQuestionStatusWire::Relayed),
        ]
    );
    let batches = observed.count();
    let ledger = replay(&p, "client_relay_record: stale relay").await;
    assert_eq!(
        commands
            .no_response(None, owner, 0x6A63A, no_response_one())
            .await
            .map(|receipt| no_response_numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    nothing_written(
        &p,
        &observed,
        batches,
        &ledger,
        "client_relay_record: stale relay",
    )
    .await;

    // A no response judged on a snapshot taken before another member's
    // answer conflicts on the relay stream and writes nothing; retried, the
    // same command is judged on fresh facts: the answered question takes no
    // no response.
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    let answered = commands
        .answer(owner, 0x6A63B, 1)
        .await
        .expect("client_relay_record: answer");
    assert_eq!((answered.question, answered.statement), (1, Some(1)));
    let answered_batch = observed.last();
    assert_eq!(
        declarations(&answered_batch),
        [(TOPIC, 3), (relay_stream, 5)].into()
    );
    let ClientRelayEvent::ClientStatementRecorded(answer) =
        relay_event(&answered_batch.events[0]).clone()
    else {
        panic!("client_relay_record: the answer records a statement");
    };
    assert_eq!(
        (answer.statement, answer.kind, answer.recorder),
        (1, ClientStatementKind::Answer { question: 1 }, owner)
    );
    let latest_no_response = || NoResponse {
        question: 1,
        relay: 2,
        checked_on: CHECKED_ON,
        reason: REASON,
    };
    let before = replay(&p, "client_relay_record: relay conflict").await;
    assert_eq!(
        commands
            .no_response(Some(pinned), member, 0x6A63C, latest_no_response())
            .await
            .map(|receipt| no_response_numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(
        declarations(&failed),
        [(TOPIC, 3), (relay_stream, 5)].into()
    );
    assert_eq!(
        failed.idempotency.request_digest,
        no_response_digest(1, 2, CHECKED_ON, REASON)
    );
    assert_eq!(failed.content_writes.len(), 1);
    assert_eq!(
        replay(&p, "client_relay_record: relay conflict")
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
            .no_response(None, member, 0x6A63C, latest_no_response())
            .await
            .map(|receipt| no_response_numbers(&receipt)),
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&ClientRelayError::AlreadyAnswered)
        ))
    );
    nothing_written(
        &p,
        &observed,
        batches,
        &before,
        "client_relay_record: already answered",
    )
    .await;
    assert_eq!(
        commands.statuses().await,
        [
            (2, ClientQuestionStatusWire::NoAnswerRecorded),
            (1, ClientQuestionStatusWire::AnswerRecorded),
        ]
    );

    // An answered question may still be relayed; it stays answered.
    let third_relayed = commands
        .relay(
            None,
            owner,
            0x6A63D,
            Relay {
                question: 1,
                channel: ClientChannel::Call,
                relayed_on: CHECKED_ON,
            },
        )
        .await
        .expect("client_relay_record: relay after the answer");
    assert_eq!(relayed_numbers(&third_relayed), (1, 3));
    let third_relayed_batch = observed.last();
    assert_eq!(
        declarations(&third_relayed_batch),
        [(TOPIC, 3), (relay_stream, 6)].into()
    );
    assert_header(&third_relayed_batch, owner, 0x6A63D);

    // The relay stream holds every record in commit order; the topic,
    // decision and statement streams and every non-relay fact of the
    // workbench snapshot are exactly the seed's.
    let relay_events = p.reader.load_events(relay_stream).await.unwrap();
    assert_eq!(
        relay_events,
        [
            first_posed_batch.events.clone(),
            second_posed_batch.events.clone(),
            relayed_batch.events.clone(),
            recorded_batch.events.clone(),
            second_relayed_batch.events.clone(),
            answered_batch.events.clone(),
            third_relayed_batch.events.clone(),
        ]
        .concat()
    );
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    assert_eq!(
        p.reader.load_events(decision).await.unwrap(),
        decision_events
    );
    assert_eq!(
        p.reader.load_events(OWNER_AGREE).await.unwrap(),
        statement_events
    );
    replay(&p, "client_relay_record: gap free")
        .await
        .validate_gap_free()
        .unwrap();
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts, seeded.access.facts);
    assert_eq!(
        snapshot
            .events
            .iter()
            .filter(|recorded| recorded.header.stream_id != relay_stream)
            .cloned()
            .collect::<Vec<_>>(),
        seeded.events,
        "client_relay_record: non-relay workbench facts unchanged"
    );
    assert_eq!(
        snapshot
            .events
            .iter()
            .filter(|recorded| recorded.header.stream_id == relay_stream)
            .cloned()
            .collect::<Vec<_>>(),
        relay_events,
        "client_relay_record: the relay stream belongs to the topic workbench"
    );
    let state = fold_client_relay(&snapshot).unwrap();
    assert_eq!(state.version, 7);
    let ClientRelayEvent::ClientQuestionRelayed(second_relay) =
        relay_event(&relay_events[4]).clone()
    else {
        panic!("client_relay_record: relay 2");
    };
    let ClientRelayEvent::ClientQuestionRelayed(third_relay) =
        relay_event(&relay_events[6]).clone()
    else {
        panic!("client_relay_record: relay 3");
    };
    assert_eq!(
        (
            second_relay.relay,
            second_relay.relayer,
            third_relay.relay,
            third_relay.relayer
        ),
        (2, member, 3, owner)
    );
    assert_eq!(
        state
            .relays
            .iter()
            .map(|record| (record.event_id, record.relayed.clone()))
            .collect::<Vec<_>>(),
        [
            (relay_events[2].header.event_id, first_relayed.clone()),
            (relay_events[4].header.event_id, second_relay.clone()),
            (relay_events[6].header.event_id, third_relay.clone()),
        ]
    );
    assert_eq!(
        state
            .no_responses
            .iter()
            .map(|record| (record.event_id, record.recorded.clone()))
            .collect::<Vec<_>>(),
        [(relay_events[3].header.event_id, first_no_response.clone())]
    );
    assert_eq!(
        state
            .relays_of(1)
            .map(|record| record.relayed.relay)
            .collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert_eq!(state.relays_of(2).count(), 0);
    assert_eq!(
        state
            .no_responses_of(1)
            .map(|record| record.recorded.no_response)
            .collect::<Vec<_>>(),
        [1]
    );
    assert_eq!(
        state.latest_relay(1).map(|record| record.relayed.relay),
        Some(3)
    );
    assert!(state.no_response_for(1).is_some());
    assert!(state.no_response_for(3).is_none());
    assert_eq!(
        (
            state.question_status(1),
            state.question_status(2),
            state.question_status(9)
        ),
        (
            Some(ClientQuestionStatus::AnswerRecorded),
            Some(ClientQuestionStatus::Kept),
            None
        )
    );
    assert_eq!(state.statements.len(), 1, "no response is not a statement");

    // Every current member reads the same S-11 (but its read time): the
    // relays and the no response in ascending number with the members'
    // handles, the later answer deciding the status; an outsider and a
    // missing topic read alike.
    let recorded_at = |index: usize| relay_events[index].header.recorded_at;
    let expected = ClientRelayWire {
        schema_version: 1,
        topic_version: 3,
        read_at_micros: 0,
        context_targets: ideapot_wire::ClientContextCandidatesWire {
            claims: vec![],
            invariants: vec![],
            decision: Some(ideapot_wire::ClientDecisionCandidateWire {
                wording_version: 1,
                text: "Adopt a written-decision pilot".into(),
            }),
        },
        questions: vec![
            ClientQuestionWire {
                question: 2,
                text: QUESTION_TWO.into(),
                author: MEMBER_HANDLE.into(),
                topic_version: 3,
                posed_at_micros: recorded_at(1),
                status: ClientQuestionStatusWire::NoAnswerRecorded,
                answers: vec![],
                relays: vec![],
                no_responses: vec![],
            },
            ClientQuestionWire {
                question: 1,
                text: QUESTION_ONE.into(),
                author: MEMBER_HANDLE.into(),
                topic_version: 3,
                posed_at_micros: recorded_at(0),
                status: ClientQuestionStatusWire::AnswerRecorded,
                answers: vec![ClientAnswerWire {
                    statement: 1,
                    quote: QUOTE.into(),
                    speaker: SPEAKER.into(),
                    channel: ClientChannelWire::Call,
                    source_time_micros: CHECKED_ON,
                    recorder: OWNER_HANDLE.into(),
                    topic_version: 3,
                    recorded_at_micros: recorded_at(5),
                    context_change: None,
                    interpretations: vec![],
                    corrections: vec![],
                    superseded_by: None,
                    supersedes: None,
                }],
                relays: vec![
                    ClientQuestionRelayWire {
                        relay: 1,
                        channel: ClientChannelWire::Email,
                        relayed_on_micros: RELAYED_ON,
                        relayer: OWNER_HANDLE.into(),
                        topic_version: 3,
                        recorded_at_micros: recorded_at(2),
                    },
                    ClientQuestionRelayWire {
                        relay: 2,
                        channel: ClientChannelWire::Meeting,
                        relayed_on_micros: CHECKED_ON,
                        relayer: MEMBER_HANDLE.into(),
                        topic_version: 3,
                        recorded_at_micros: recorded_at(4),
                    },
                    ClientQuestionRelayWire {
                        relay: 3,
                        channel: ClientChannelWire::Call,
                        relayed_on_micros: CHECKED_ON,
                        relayer: OWNER_HANDLE.into(),
                        topic_version: 3,
                        recorded_at_micros: recorded_at(6),
                    },
                ],
                no_responses: vec![ClientNoResponseWire {
                    no_response: 1,
                    relay: 1,
                    checked_on_micros: CHECKED_ON,
                    reason: REASON.into(),
                    recorder: MEMBER_HANDLE.into(),
                    topic_version: 3,
                    recorded_at_micros: recorded_at(3),
                }],
            },
        ],
        opinions: vec![],
        official: None,
        result_relays: vec![],
        latest_client_review: None,
        review_evidence_candidates: vec![],
    };
    let service = commands.service();
    let mut reads = Vec::new();
    for viewer in [owner, member] {
        let (mut read, position) = service.read_reflected(viewer, TOPIC).await.unwrap();
        read.read_at_micros = 0;
        reads.push((read, position));
    }
    assert_eq!(
        reads[0], reads[1],
        "client_relay_record: every member reads alike"
    );
    assert_eq!(reads[0].0, expected);
    for (viewer, topic_id) in [(OUTSIDER, TOPIC), (owner, MISSING_TOPIC)] {
        assert_eq!(
            service
                .read_reflected(viewer, topic_id)
                .await
                .map(|(read, _)| read.questions.len()),
            Err(WorkbenchError::NotFound),
            "client_relay_record: outsiders and missing topics look alike"
        );
    }

    // A member removed after the judged snapshot cannot commit: the topic
    // stream expectation conflicts and nothing is written; the removed
    // member's earlier relay command is then refused before any replay.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x6A800, 0x6A800);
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
        .pose(member, 0x6A641, QUESTION_ONE)
        .await
        .expect("client_relay_record: membership question");
    let member_relay = || Relay {
        question: 1,
        channel: ClientChannel::Message,
        relayed_on: RELAYED_ON,
    };
    let kept_relay = commands
        .relay(None, member, 0x6A642, member_relay())
        .await
        .expect("client_relay_record: membership relay");
    assert_eq!(relayed_numbers(&kept_relay), (1, 1));
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    let mut removal = batch(owner, 0x6A660, &[(TOPIC, 3, 1)]);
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
        .expect("client_relay_record: competing removal");
    let before = replay(&p, "client_relay_record: membership conflict").await;
    assert_eq!(
        commands
            .no_response(
                Some(pinned.clone()),
                member,
                0x6A643,
                NoResponse {
                    question: 1,
                    relay: 1,
                    checked_on: CHECKED_ON,
                    reason: REASON,
                },
            )
            .await
            .map(|receipt| no_response_numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(
        declarations(&failed),
        [(TOPIC, 3), (relay_stream, 2)].into()
    );
    assert_eq!(
        failed.idempotency.request_digest,
        no_response_digest(1, 1, CHECKED_ON, REASON)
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
    assert_eq!(
        commands
            .relay(Some(pinned), member, 0x6A644, member_relay())
            .await
            .map(|receipt| relayed_numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert_eq!(
        declarations(&failed),
        [(TOPIC, 3), (relay_stream, 2)].into()
    );
    assert_eq!(
        failed.idempotency.request_digest,
        relay_digest(1, 3, RELAYED_ON)
    );
    assert_eq!(
        replay(&p, "client_relay_record: membership conflict")
            .await
            .events,
        before.events
    );
    let batches = observed.count();
    assert_eq!(
        commands
            .relay(None, member, 0x6A642, member_relay())
            .await
            .map(|receipt| relayed_numbers(&receipt)),
        Err(WorkbenchError::NotFound),
        "client_relay_record: a removed member's retry is not replayed"
    );
    nothing_written(
        &p,
        &observed,
        batches,
        &before,
        "client_relay_record: replay authorized",
    )
    .await;
    assert_eq!(p.reader.load_events(relay_stream).await.unwrap().len(), 2);
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap().len(), 4);

    // Every reachable fault rolls back the whole batch, content and receipt
    // included; the recovered command then replays without another commit.
    // Relays have no ContentWrite stage; no responses exercise all stages.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x6A900, 0x6A900);
        let observed = ObservedCommit::new(p.commit.clone(), false);
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let committing = Commands {
            p: &p,
            commit: &observed,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        let capturing = Commands {
            commit: &capture,
            ..committing
        };
        committing
            .pose(member, 0x6A651, QUESTION_ONE)
            .await
            .expect("client_relay_record: fault question");
        let fault_relay = || Relay {
            question: 1,
            channel: ClientChannel::Other,
            relayed_on: RELAYED_ON,
        };
        assert_eq!(
            capturing
                .relay(None, owner, 0x6A652, fault_relay())
                .await
                .map(|receipt| relayed_numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let relayed = capture.last();
        assert_eq!((relayed.events.len(), relayed.content_writes.len()), (1, 0));
        assert_eq!(
            declarations(&relayed),
            [(TOPIC, 3), (relay_stream, 1)].into()
        );
        if stage == CommitStage::ContentWrite {
            p.commit
                .commit(relayed.clone())
                .await
                .expect("client_relay_record: relay has no content-write stage");
        } else {
            rolled_back(h, &p, &relayed, stage).await;
        }
        assert_eq!(p.reader.load_events(relay_stream).await.unwrap().len(), 2);
        let captured = capture.count();
        assert_eq!(
            capturing
                .relay(None, owner, 0x6A652, fault_relay())
                .await
                .map(|receipt| relayed_numbers(&receipt)),
            Ok((1, 1)),
            "client_relay_record fault_{stage:?}: the recovered relay replays"
        );
        assert_eq!(capture.count(), captured);
        let fault_no_response = || NoResponse {
            question: 1,
            relay: 1,
            checked_on: CHECKED_ON,
            reason: REASON,
        };
        assert_eq!(
            capturing
                .no_response(None, member, 0x6A653, fault_no_response())
                .await
                .map(|receipt| no_response_numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let recorded = capture.last();
        assert_eq!(
            (recorded.events.len(), recorded.content_writes.len()),
            (1, 1)
        );
        assert_eq!(
            declarations(&recorded),
            [(TOPIC, 3), (relay_stream, 2)].into()
        );
        rolled_back(h, &p, &recorded, stage).await;
        let captured = capture.count();
        assert_eq!(
            capturing
                .no_response(None, member, 0x6A653, fault_no_response())
                .await
                .map(|receipt| no_response_numbers(&receipt)),
            Ok((1, 1)),
            "client_relay_record fault_{stage:?}: the recovered no response replays"
        );
        assert_eq!(capture.count(), captured);
        for (stream, stored) in [
            (relay_stream, 3),
            (TOPIC, 3),
            (decision, 1),
            (OWNER_AGREE, 1),
        ] {
            assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
        }
        assert_eq!(
            capturing.state().await.question_status(1),
            Some(ClientQuestionStatus::NoResponseRecorded)
        );
        replay(&p, "client_relay_record: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "client_relay_record: relayed no_response_recorded attributed replay digest_conflict not_relayed no_response_twice not_member stale_relay relay_conflict already_answered relayed_after_answer streams_unchanged reads_alike membership_conflict replay_authorized rollback\n",
    );
}
