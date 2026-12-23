// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 6 client relay persistence scenario.

use super::client_relay_support::lp;
use super::officialization::officialization_events;
use super::*;

/// Epic 6 entry 1: client questions and recorded client answers live on the
/// topic's one client relay stream, attributed to the topic workbench (the
/// memory `belongs` arm, the PG/Turso first-attribution rows), and never
/// touch the topic, decision or statement streams. A non-related member
/// keeps a question and the owner records the client's answer; replays, a
/// mismatched retry, a missing question, a non-member, a relay write or a
/// removal committed after the judged snapshot and every commit fault behave
/// the same on every backend, and every current member reads the same S-11.
pub(super) async fn client_relay(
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
        ClientChannel, ClientQuestionPosed, ClientRelayError, ClientRelayEvent, ClientRelayReceipt,
        ClientRelayService, ClientStatementKind, ClientStatementRecorded,
        PoseClientQuestionRequest, RecordClientAnswerRequest, TopicCommandPorts,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{
        ClientAnswerWire, ClientChannelWire, ClientQuestionStatusWire, ClientQuestionWire,
        ClientRelayWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x6A000);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x6A010);
    const OUTSIDER: Uuid = Uuid::from_u128(0x6A0FF);
    const MISSING_TOPIC: Uuid = Uuid::from_u128(0x6A0FE);
    const OWNER_HANDLE: &str = "relay_owner";
    const MEMBER_HANDLE: &str = "relay_member";
    const QUESTION_ONE: &str = "Did the pilot reach your teams?";
    const QUESTION_TWO: &str = "Who signs off the rollout?";
    const QUOTE_ONE: &str = "We saw the pilot in the March review.";
    const SPEAKER_ONE: &str = "Ms. Han, client PM";
    const QUOTE_TWO: &str = "The pilot reached two of our teams.";
    const SPEAKER_TWO: &str = "Mr. Lee, client lead";
    /// 2025-11-03 00:00 UTC, before the fixed clock.
    const SAID_ON: i64 = 1_762_128_000_000_000;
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
            content_id: Uuid::from_u128(0x6A020 + counter),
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
            other => panic!("client_relay: not a client relay event: {other:?}"),
        }
    }
    fn numbers(receipt: &ClientRelayReceipt) -> (u64, Option<u64>) {
        (receipt.question, receipt.statement)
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
    }
    fn question_digest(question: &str) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"client-question-v1");
        hasher.update(TOPIC.as_bytes());
        lp(&mut hasher, question);
        hasher.finalize().into()
    }
    fn answer_digest(question: u64, quote: &str, speaker: &str, channel: u8) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"client-answer-v1");
        hasher.update(TOPIC.as_bytes());
        hasher.update(question.to_be_bytes());
        lp(&mut hasher, quote);
        lp(&mut hasher, speaker);
        hasher.update([channel]);
        hasher.update(SAID_ON.to_be_bytes());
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
    /// One client answer as the request carries it (untrimmed).
    struct Answer<'a> {
        question: u64,
        quote: &'a str,
        speaker: &'a str,
        channel: ClientChannel,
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
            pinned: Option<WorkbenchSnapshot>,
            who: Uuid,
            command: u128,
            question: &str,
        ) -> Result<ClientRelayReceipt, WorkbenchError> {
            let reads = self.named(pinned);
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
                    changes: vec![],
                },
            )
            .await
        }
        fn relay(&self) -> ClientRelayService {
            ClientRelayService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
        }
    }
    /// Raw fixture at topic version 3 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates only itself,
    /// proposes wording v1 and agrees to it.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x6A050,
            &[(TOPIC, 0, 3), (decision, 0, 1), (OWNER_AGREE, 0, 1)],
        );
        seed.content_writes = [
            "Client relay pilot",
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
        p.commit.commit(seed).await.expect("client_relay: seed");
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
        let before = replay(p, "client_relay: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "client_relay fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "client_relay: rollback").await.events,
            before.events,
            "client_relay fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "client_relay fault_{stage:?}: no partial stream"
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
            "client_relay fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("client_relay: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("client_relay: retry"),
            receipt
        );
    }

    let decision = decision_stream_id(TOPIC);
    let relay = client_relay_stream_id(TOPIC);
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
    assert!(p.reader.load_events(relay).await.unwrap().is_empty());
    let ids = FakeId::new(0x6A100, 0x6A100);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };

    // The non-related member keeps question 1: one event on the relay
    // stream, one trimmed body, judged at topic version 3.
    let posed = commands
        .pose(None, member, 0x6A031, &format!("  {QUESTION_ONE}\n "))
        .await
        .expect("client_relay: pose");
    assert_eq!(numbers(&posed), (1, None));
    assert!(!posed.cursor.is_empty());
    let posed_batch = observed.last();
    assert_eq!(declarations(&posed_batch), [(TOPIC, 3), (relay, 0)].into());
    assert_eq!(
        written(&posed_batch),
        [(issued(0x6A100), QUESTION_ONE.to_owned())]
    );
    assert_eq!(
        posed_batch.idempotency.key,
        IdempotencyKey {
            principal_id: member,
            command_type: "PoseClientQuestion".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x6A031),
        }
    );
    assert_eq!(
        posed_batch.idempotency.request_digest,
        question_digest(QUESTION_ONE)
    );
    let first_posed = ClientQuestionPosed {
        question: 1,
        topic_id: TOPIC,
        topic_version: 3,
        author: member,
        body: issued(0x6A100),
    };
    assert_eq!(
        relay_event(&posed_batch.events[0]),
        &ClientRelayEvent::ClientQuestionPosed(first_posed.clone())
    );
    assert_eq!(relay_event(&posed_batch.events[0]).topic_id(), TOPIC);
    assert_header(&posed_batch, member, 0x6A031);
    assert_eq!(
        p.reader.load_events(relay).await.unwrap(),
        posed_batch.events
    );
    assert_eq!(
        p.content.get(&issued(0x6A100)).await.unwrap().as_deref(),
        Some(QUESTION_ONE)
    );

    // The owner records the client's answer to question 1: one event, the
    // trimmed quote and speaker, statement 1.
    let answered = commands
        .answer(
            None,
            owner,
            0x6A032,
            Answer {
                question: 1,
                quote: &format!("\n{QUOTE_ONE}  "),
                speaker: &format!(" {SPEAKER_ONE} "),
                channel: ClientChannel::Email,
            },
        )
        .await
        .expect("client_relay: answer");
    assert_eq!(numbers(&answered), (1, Some(1)));
    assert!(!answered.cursor.is_empty());
    let answered_batch = observed.last();
    assert_eq!(
        declarations(&answered_batch),
        [(TOPIC, 3), (relay, 1)].into()
    );
    assert_eq!(
        written(&answered_batch),
        [
            (issued(0x6A102), QUOTE_ONE.to_owned()),
            (issued(0x6A103), SPEAKER_ONE.to_owned()),
        ]
    );
    assert_eq!(
        answered_batch.idempotency.key,
        IdempotencyKey {
            principal_id: owner,
            command_type: "RecordClientAnswer".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x6A032),
        }
    );
    assert_eq!(
        answered_batch.idempotency.request_digest,
        answer_digest(1, QUOTE_ONE, SPEAKER_ONE, 2)
    );
    let first_answer = ClientStatementRecorded {
        statement: 1,
        statement_id: Uuid::from_u128(0x6A101),
        topic_id: TOPIC,
        topic_version: 3,
        kind: ClientStatementKind::Answer { question: 1 },
        quote: issued(0x6A102),
        speaker: issued(0x6A103),
        channel: ClientChannel::Email,
        source_time_micros: SAID_ON,
        recorder: owner,
        changes: None,
        supersedes: None,
    };
    assert_eq!(
        relay_event(&answered_batch.events[0]),
        &ClientRelayEvent::ClientStatementRecorded(first_answer.clone())
    );
    assert_eq!(relay_event(&answered_batch.events[0]).topic_id(), TOPIC);
    assert_header(&answered_batch, owner, 0x6A032);
    assert!(answered_batch
        .events
        .iter()
        .chain(&posed_batch.events)
        .all(|recorded| recorded.header.event_id != first_answer.statement_id));
    assert_eq!(
        p.reader.load_events(relay).await.unwrap(),
        [posed_batch.events.clone(), answered_batch.events.clone()].concat()
    );
    for (reference, body) in [
        (&first_answer.quote, QUOTE_ONE),
        (&first_answer.speaker, SPEAKER_ONE),
    ] {
        assert_eq!(
            p.content.get(reference).await.unwrap().as_deref(),
            Some(body)
        );
    }

    // The same command replays its receipt without a commit; the same
    // command id with another quote conflicts; a missing question and a
    // non-member are refused; none of them attempts a commit.
    let batches = observed.count();
    let ledger = replay(&p, "client_relay: replay").await;
    let replayed = commands
        .answer(
            None,
            owner,
            0x6A032,
            Answer {
                question: 1,
                quote: &format!("\n{QUOTE_ONE}  "),
                speaker: &format!(" {SPEAKER_ONE} "),
                channel: ClientChannel::Email,
            },
        )
        .await
        .expect("client_relay: replay");
    assert_eq!(replayed, answered);
    assert_eq!(
        commands
            .pose(None, member, 0x6A031, QUESTION_ONE)
            .await
            .expect("client_relay: question replay"),
        posed
    );
    assert_eq!(
        commands
            .answer(
                None,
                owner,
                0x6A032,
                Answer {
                    question: 1,
                    quote: "Another quote",
                    speaker: SPEAKER_ONE,
                    channel: ClientChannel::Email,
                },
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        commands
            .answer(
                None,
                owner,
                0x6A033,
                Answer {
                    question: 9,
                    quote: QUOTE_ONE,
                    speaker: SPEAKER_ONE,
                    channel: ClientChannel::Email,
                },
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&ClientRelayError::NoSuchQuestion)
        ))
    );
    assert_eq!(
        commands
            .pose(None, OUTSIDER, 0x6A034, QUESTION_TWO)
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        commands
            .answer(
                None,
                OUTSIDER,
                0x6A035,
                Answer {
                    question: 1,
                    quote: QUOTE_ONE,
                    speaker: SPEAKER_ONE,
                    channel: ClientChannel::Email,
                },
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        observed.count(),
        batches,
        "client_relay: no commit attempted"
    );
    assert_eq!(
        replay(&p, "client_relay: replay").await.events,
        ledger.events
    );

    // An answer judged on a snapshot taken before another member's relay
    // write conflicts on the relay stream and writes nothing; retried, the
    // same command is judged on fresh facts and gets the next statement.
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    let second_question = commands
        .pose(None, owner, 0x6A036, QUESTION_TWO)
        .await
        .expect("client_relay: second question");
    assert_eq!(numbers(&second_question), (2, None));
    let second_posed_batch = observed.last();
    assert_eq!(
        declarations(&second_posed_batch),
        [(TOPIC, 3), (relay, 2)].into()
    );
    assert_header(&second_posed_batch, owner, 0x6A036);
    let before = replay(&p, "client_relay: relay conflict").await;
    let second_answer = || Answer {
        question: 1,
        quote: QUOTE_TWO,
        speaker: SPEAKER_TWO,
        channel: ClientChannel::Meeting,
    };
    assert_eq!(
        commands
            .answer(Some(pinned), member, 0x6A037, second_answer())
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(declarations(&failed), [(TOPIC, 3), (relay, 2)].into());
    assert_eq!(
        replay(&p, "client_relay: relay conflict").await.events,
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
        .answer(None, member, 0x6A037, second_answer())
        .await
        .expect("client_relay: retried answer");
    assert_eq!(numbers(&retried), (1, Some(2)));
    let retried_batch = observed.last();
    assert_eq!(
        declarations(&retried_batch),
        [(TOPIC, 3), (relay, 3)].into()
    );
    assert_eq!(
        retried_batch.idempotency.request_digest,
        answer_digest(1, QUOTE_TWO, SPEAKER_TWO, 0)
    );
    assert_header(&retried_batch, member, 0x6A037);
    let ClientRelayEvent::ClientStatementRecorded(second_recorded) =
        relay_event(&retried_batch.events[0]).clone()
    else {
        panic!("client_relay: retried answer records a statement");
    };
    let [(second_quote, quote_body), (second_speaker, speaker_body)] =
        <[(ContentRef, String); 2]>::try_from(written(&retried_batch))
            .expect("client_relay: quote and speaker written");
    assert_eq!(
        (quote_body.as_str(), speaker_body.as_str()),
        (QUOTE_TWO, SPEAKER_TWO)
    );
    assert_ne!(second_recorded.statement_id, first_answer.statement_id);
    assert_eq!(
        second_recorded,
        ClientStatementRecorded {
            statement: 2,
            statement_id: second_recorded.statement_id,
            topic_id: TOPIC,
            topic_version: 3,
            kind: ClientStatementKind::Answer { question: 1 },
            quote: second_quote,
            speaker: second_speaker,
            channel: ClientChannel::Meeting,
            source_time_micros: SAID_ON,
            recorder: member,
            changes: None,
            supersedes: None,
        }
    );

    // The relay stream holds both questions and both answers in commit
    // order; the topic, decision and statement streams and every non-relay
    // fact of the workbench snapshot are exactly the seed's.
    let relay_events = p.reader.load_events(relay).await.unwrap();
    assert_eq!(
        relay_events,
        [
            posed_batch.events.clone(),
            answered_batch.events.clone(),
            second_posed_batch.events.clone(),
            retried_batch.events.clone(),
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
    replay(&p, "client_relay: gap free")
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
            .filter(|recorded| recorded.header.stream_id != relay)
            .cloned()
            .collect::<Vec<_>>(),
        seeded.events,
        "client_relay: non-relay workbench facts unchanged"
    );
    assert_eq!(
        snapshot
            .events
            .iter()
            .filter(|recorded| recorded.header.stream_id == relay)
            .cloned()
            .collect::<Vec<_>>(),
        relay_events,
        "client_relay: the relay stream belongs to the topic workbench"
    );
    let state = fold_client_relay(&snapshot).unwrap();
    assert_eq!(state.version, 4);
    assert_eq!(
        state
            .questions
            .iter()
            .map(|record| (record.event_id, record.posed.question, record.posed.author))
            .collect::<Vec<_>>(),
        [
            (relay_events[0].header.event_id, 1, member),
            (relay_events[2].header.event_id, 2, owner),
        ]
    );
    assert_eq!(
        state
            .statements
            .iter()
            .map(|record| (record.event_id, record.recorded.clone()))
            .collect::<Vec<_>>(),
        [
            (relay_events[1].header.event_id, first_answer.clone()),
            (relay_events[3].header.event_id, second_recorded.clone()),
        ]
    );

    // Every current member reads the same S-11 (but its read time); an
    // outsider and a missing topic read alike.
    let posed_at = relay_events[0].header.recorded_at;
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
                author: OWNER_HANDLE.into(),
                topic_version: 3,
                posed_at_micros: relay_events[2].header.recorded_at,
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
                posed_at_micros: posed_at,
                status: ClientQuestionStatusWire::AnswerRecorded,
                answers: vec![
                    ClientAnswerWire {
                        statement: 1,
                        quote: QUOTE_ONE.into(),
                        speaker: SPEAKER_ONE.into(),
                        channel: ClientChannelWire::Email,
                        source_time_micros: SAID_ON,
                        recorder: OWNER_HANDLE.into(),
                        topic_version: 3,
                        recorded_at_micros: relay_events[1].header.recorded_at,
                        context_change: None,
                        interpretations: vec![],
                        corrections: vec![],
                        superseded_by: None,
                        supersedes: None,
                    },
                    ClientAnswerWire {
                        statement: 2,
                        quote: QUOTE_TWO.into(),
                        speaker: SPEAKER_TWO.into(),
                        channel: ClientChannelWire::Meeting,
                        source_time_micros: SAID_ON,
                        recorder: MEMBER_HANDLE.into(),
                        topic_version: 3,
                        recorded_at_micros: relay_events[3].header.recorded_at,
                        context_change: None,
                        interpretations: vec![],
                        corrections: vec![],
                        superseded_by: None,
                        supersedes: None,
                    },
                ],
                relays: vec![],
                no_responses: vec![],
            },
        ],
        opinions: vec![],
        official: None,
        result_relays: vec![],
        latest_client_review: None,
        review_evidence_candidates: vec![],
    };
    let service = commands.relay();
    let mut reads = Vec::new();
    for viewer in [owner, member] {
        let (mut read, position) = service.read_reflected(viewer, TOPIC).await.unwrap();
        read.read_at_micros = 0;
        reads.push((read, position));
    }
    assert_eq!(reads[0], reads[1], "client_relay: every member reads alike");
    assert_eq!(reads[0].0, expected);
    for (viewer, topic_id) in [(OUTSIDER, TOPIC), (owner, MISSING_TOPIC)] {
        assert_eq!(
            service
                .read_reflected(viewer, topic_id)
                .await
                .map(|(read, _)| read.questions.len()),
            Err(WorkbenchError::NotFound),
            "client_relay: outsiders and missing topics look alike"
        );
    }

    // A member removed after the judged snapshot cannot commit: the topic
    // stream expectation conflicts and nothing is written; the removed
    // member's earlier command is then refused before any replay.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x6A200, 0x6A200);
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
        .pose(None, member, 0x6A041, QUESTION_ONE)
        .await
        .expect("client_relay: membership fixture");
    assert_eq!(numbers(&kept), (1, None));
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    let mut removal = batch(owner, 0x6A060, &[(TOPIC, 3, 1)]);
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
        .expect("client_relay: competing removal");
    let before = replay(&p, "client_relay: membership conflict").await;
    assert_eq!(
        commands
            .answer(
                Some(pinned),
                member,
                0x6A042,
                Answer {
                    question: 1,
                    quote: QUOTE_ONE,
                    speaker: SPEAKER_ONE,
                    channel: ClientChannel::Call,
                },
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(declarations(&failed), [(TOPIC, 3), (relay, 1)].into());
    assert_eq!(
        failed.idempotency.request_digest,
        answer_digest(1, QUOTE_ONE, SPEAKER_ONE, 1)
    );
    assert_eq!(
        replay(&p, "client_relay: membership conflict").await.events,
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
            .pose(None, member, 0x6A041, QUESTION_ONE)
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::NotFound),
        "client_relay: a removed member's retry is not replayed"
    );
    assert_eq!(
        observed.count(),
        batches,
        "client_relay: no commit attempted"
    );
    assert_eq!(p.reader.load_events(relay).await.unwrap().len(), 1);
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap().len(), 4);

    // Every fault rolls back the whole question and the whole answer,
    // content and receipt included.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x6A300, 0x6A300);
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
                .pose(None, member, 0x6A051, QUESTION_ONE)
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let question = capture.last();
        assert_eq!(
            (question.events.len(), question.content_writes.len()),
            (1, 1)
        );
        rolled_back(h, &p, &question, stage).await;
        assert_eq!(p.reader.load_events(relay).await.unwrap().len(), 1);
        assert_eq!(
            capturing
                .answer(
                    None,
                    owner,
                    0x6A052,
                    Answer {
                        question: 1,
                        quote: QUOTE_ONE,
                        speaker: SPEAKER_ONE,
                        channel: ClientChannel::Other,
                    },
                )
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let answer = capture.last();
        assert_eq!((answer.events.len(), answer.content_writes.len()), (1, 2));
        assert_eq!(declarations(&answer), [(TOPIC, 3), (relay, 1)].into());
        rolled_back(h, &p, &answer, stage).await;
        for (stream, stored) in [(relay, 2), (TOPIC, 3), (decision, 1), (OWNER_AGREE, 1)] {
            assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
        }
        replay(&p, "client_relay: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "client_relay: posed answered attributed replay digest_conflict no_such_question not_member relay_conflict streams_unchanged reads_alike membership_conflict replay_authorized rollback\n",
    );
}
