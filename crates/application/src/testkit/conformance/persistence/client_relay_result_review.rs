// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 6 result review relay persistence scenario.

use super::officialization::officialization_events;
use super::*;

/// Epic 6 entry 7: a member records that they relayed the current official
/// result to the client, as previewed (official version and standing), how
/// and on which day. It is a nested arm of the one client relay stream,
/// attributed to the topic workbench, declares the topic, relay and official
/// streams and writes the relay stream only. A refusal without official
/// content, replays, a mismatched retry, a non-member, a stale preview, an
/// official stream write or a removal committed after the judged snapshot,
/// a removed member's retry and every commit fault behave the same on every
/// backend, and every current member reads the same S-11 result review and
/// S-02 latest client relay.
pub(super) async fn client_relay_result_review(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        client_relay_stream_id, fold_client_relay, officialize_decision,
        record_result_review_relay, ClientChannel, ClientRelayError, ClientRelayEvent,
        ClientRelayService, OfficialContentService, OfficializeDecisionRequest,
        ReconsiderationEvent, ReconsiderationOpened, RecordResultReviewRelayRequest,
        RelayedOfficialStanding, ResultReviewRelayReceipt, ResultReviewRelayed, TopicCommandPorts,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{
        ClientChannelWire, ClientRelayOfficialWire, OfficialAgreementStateWire,
        OfficialClientRelayWire, ResultRelayCurrencyWire, ResultRelayWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x6A700);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x6A710);
    const MEMBER_AGREE: Uuid = Uuid::from_u128(0x6A711);
    const OUTSIDER: Uuid = Uuid::from_u128(0x6A7FF);
    const OWNER_HANDLE: &str = "result_owner";
    const MEMBER_HANDLE: &str = "result_member";
    const WORDING: &str = "Adopt the written-decision pilot";
    const CONDITIONS: &str = "Only reversible steps";
    const NOW_MILLIS: i64 = 1_762_300_000_000;
    const NOW_MICROS: i64 = NOW_MILLIS * 1_000;
    const DAY_MICROS: i64 = 86_400_000_000;
    /// 2025-11-04 00:00 UTC, the fixed clock's day: the officialization day.
    const TODAY: i64 = 1_762_214_400_000_000;
    /// 2025-11-03 00:00 UTC, the day before the officialization.
    const YESTERDAY: i64 = TODAY - DAY_MICROS;
    /// The topic version the raw reconsideration opens at.
    const OPENED_AT: u64 = 5;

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
            content_id: Uuid::from_u128(0x6A720 + counter),
            version: 1,
        }
    }
    fn declarations(candidate: &CommitBatch) -> Vec<(Uuid, u64)> {
        candidate
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect()
    }
    fn relay_event(recorded: &RecordedDomainEvent) -> &ClientRelayEvent {
        match &recorded.event {
            DomainEvent::ClientRelay(event) => event,
            other => panic!("client_relay_result_review: not a client relay event: {other:?}"),
        }
    }
    fn numbers(receipt: &ResultReviewRelayReceipt) -> (u64, u64) {
        (receipt.result_relay, receipt.official_version)
    }
    fn under_reconsideration() -> RelayedOfficialStanding {
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: OPENED_AT,
        }
    }
    /// The one event of a result relay: on the relay stream, caused and
    /// correlated by the command key, the principal as actor, its canonical
    /// payload, attributed to the topic; no body and no topic-wide guard.
    fn assert_header(candidate: &CommitBatch, who: Uuid, command: u128) {
        assert!(candidate.topic_guard.is_none());
        assert!(candidate.content_writes.is_empty());
        assert!(candidate.attachment_writes.is_empty());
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
        assert_eq!(
            candidate.idempotency.key,
            IdempotencyKey {
                principal_id: who,
                command_type: "RecordResultReviewRelay".into(),
                scope_marker: TOPIC.to_string(),
                key: fixture_uuid(command),
            }
        );
    }
    fn result_digest(
        official_version: u64,
        standing: RelayedOfficialStanding,
        channel: u8,
        relayed_on: i64,
    ) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"client-result-relay-v1");
        hasher.update(TOPIC.as_bytes());
        hasher.update(official_version.to_be_bytes());
        match standing {
            RelayedOfficialStanding::Current => hasher.update([0u8]),
            RelayedOfficialStanding::UnderReconsideration {
                reconsideration,
                since_topic_version,
            } => {
                hasher.update([1u8]);
                hasher.update(reconsideration.to_be_bytes());
                hasher.update(since_topic_version.to_be_bytes());
            }
            RelayedOfficialStanding::NotCurrent {
                agreed_topic_version,
            } => {
                hasher.update([2u8]);
                hasher.update(agreed_topic_version.to_be_bytes());
            }
        }
        hasher.update([channel]);
        hasher.update(relayed_on.to_be_bytes());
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
    /// One result relay as the request carries it.
    #[derive(Clone, Copy)]
    struct Relay {
        official_version: u64,
        standing: RelayedOfficialStanding,
        channel: ClientChannel,
        relayed_on: i64,
    }
    /// The real officialization and result relay commands and the S-11 and
    /// S-02 reads, all over the named workbench.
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
        async fn officialize(&self, who: Uuid, command: u128) -> Result<u64, WorkbenchError> {
            let reads = self.named(None);
            officialize_decision(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                OfficializeDecisionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    topic_version: 4,
                    wording_version: 1,
                },
            )
            .await
            .map(|receipt| receipt.official_version)
        }
        async fn relay(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            who: Uuid,
            command: u128,
            relay: Relay,
        ) -> Result<ResultReviewRelayReceipt, WorkbenchError> {
            let reads = self.named(pinned);
            record_result_review_relay(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                RecordResultReviewRelayRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    official_version: relay.official_version,
                    standing: relay.standing,
                    channel: relay.channel,
                    relayed_on_micros: relay.relayed_on,
                },
            )
            .await
        }
        fn s11(&self) -> ClientRelayService {
            ClientRelayService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
        }
        fn s02(&self) -> OfficialContentService {
            OfficialContentService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
        }
        async fn snapshot(&self) -> WorkbenchSnapshot {
            self.p
                .workbench
                .workbench_snapshot(TOPIC)
                .await
                .unwrap()
                .unwrap()
        }
    }
    /// Raw fixture at topic version 4 in the officialization fixture's
    /// shape (account-backed principals only): the owner opens the topic,
    /// admits the member and relates both; the owner proposes wording v1 with
    /// conditions and no uncertainty; both related members agree on v1.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x6A750,
            &[
                (TOPIC, 0, 4),
                (decision, 0, 1),
                (OWNER_AGREE, 0, 1),
                (MEMBER_AGREE, 0, 1),
            ],
        );
        seed.content_writes = [
            "Result review pilot",
            "Decide the pilot",
            "Takes part in the pilot",
            WORDING,
            CONDITIONS,
            "Agreed on the pilot",
        ]
        .into_iter()
        .enumerate()
        .map(|(counter, body)| ContentWrite {
            reference: reference(counter as u128),
            body: body.into(),
        })
        .collect();
        let statement = |statement_id: Uuid, who: Uuid| {
            DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
                schema_version: 1,
                statement_id,
                decision_id: decision,
                topic_id: TOPIC,
                member: who,
                wording_version: 1,
                topic_version: 4,
                position: crate::DecisionPosition::Agree,
                reason: reference(5),
                audience: crate::StatementAudience::Holder,
            })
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
                DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                    schema_version: 1,
                    topic_id: TOPIC,
                    member_id: member,
                    reason: reference(2),
                }),
                DomainEvent::DecisionProposed(crate::DecisionProposed {
                    schema_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    topic_version: 4,
                    wording: reference(3),
                    conditions: Some(reference(4)),
                    uncertainty: None,
                    proposed_by: owner,
                    premises: None,
                }),
                statement(OWNER_AGREE, owner),
                statement(MEMBER_AGREE, member),
            ],
        );
        p.commit
            .commit(seed)
            .await
            .expect("client_relay_result_review: seed");
    }
    /// A fault at `stage` leaves nothing of `candidate`: every declared stream
    /// stays at its declared version, with no receipt; the same batch then
    /// commits once and its retry returns the same receipt.
    async fn rolled_back(
        h: &impl PersistenceHarness,
        p: &PersistencePorts,
        candidate: &CommitBatch,
        stage: CommitStage,
    ) {
        let before = replay(p, "client_relay_result_review: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "client_relay_result_review fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "client_relay_result_review: rollback")
                .await
                .events,
            before.events,
            "client_relay_result_review fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "client_relay_result_review fault_{stage:?}: no partial stream"
            );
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
            "client_relay_result_review fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("client_relay_result_review: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("client_relay_result_review: retry"),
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
            replay(p, "client_relay_result_review: refused")
                .await
                .events,
            ledger.events,
            "{label}: nothing written"
        );
    }
    /// A committed batch that conflicted left nothing: the ledger is as
    /// before and the command has no receipt.
    async fn conflicted(p: &PersistencePorts, failed: &CommitBatch, ledger: &ReplayBatch) {
        assert_eq!(
            replay(p, "client_relay_result_review: conflict")
                .await
                .events,
            ledger.events
        );
        assert!(p
            .commit
            .lookup_idempotent(&failed.idempotency.key, failed.idempotency.request_digest)
            .await
            .unwrap()
            .is_none());
    }

    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let relay_stream = client_relay_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let current_today = Relay {
        official_version: 1,
        standing: RelayedOfficialStanding::Current,
        channel: ClientChannel::Email,
        relayed_on: TODAY,
    };

    // Topic version 4, both members related and agreeing on wording v1;
    // nothing official yet.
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

    // Without official content the member's relay is refused before any
    // commit.
    let batches = observed.count();
    let ledger = replay(&p, "client_relay_result_review: no official").await;
    assert_eq!(
        commands
            .relay(None, member, 0x6A731, current_today)
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&ClientRelayError::NoOfficialContent)
        ))
    );
    nothing_written(
        &p,
        &observed,
        batches,
        &ledger,
        "client_relay_result_review: no official content",
    )
    .await;
    assert!(commands
        .s11()
        .read_reflected(owner, TOPIC)
        .await
        .unwrap()
        .0
        .official
        .is_none());

    // The owner officializes wording v1 with the real command: official
    // version 1 at topic version 4.
    assert_eq!(
        commands
            .officialize(owner, 0x6A732)
            .await
            .expect("client_relay_result_review: officialize"),
        1
    );
    let official_events = p.reader.load_events(official).await.unwrap();
    assert_eq!(official_events.len(), 1);
    let official_event_id = official_events[0].header.event_id;
    let officialized_at = official_events[0].header.recorded_at;
    let topic_events = p.reader.load_events(TOPIC).await.unwrap();
    let decision_events = p.reader.load_events(decision).await.unwrap();
    assert_eq!((topic_events.len(), decision_events.len()), (4, 1));

    // The member relays official version 1 as current by email today: one
    // event on the relay stream naming the official record, no body; the
    // topic, relay and official streams are declared in that order.
    let first = commands
        .relay(None, member, 0x6A733, current_today)
        .await
        .expect("client_relay_result_review: first relay");
    assert_eq!(numbers(&first), (1, 1));
    assert!(!first.cursor.is_empty());
    let first_batch = observed.last();
    assert_eq!(
        declarations(&first_batch),
        [(TOPIC, 4), (relay_stream, 0), (official, 1)]
    );
    assert_header(&first_batch, member, 0x6A733);
    assert_eq!(
        first_batch.idempotency.request_digest,
        result_digest(1, RelayedOfficialStanding::Current, 2, TODAY)
    );
    let first_relayed = ResultReviewRelayed {
        result_relay: 1,
        topic_id: TOPIC,
        topic_version: 4,
        official_event_id,
        official_version: 1,
        wording_version: 1,
        official_topic_version: 4,
        standing: RelayedOfficialStanding::Current,
        channel: ClientChannel::Email,
        relayed_on_micros: TODAY,
        relayer: member,
    };
    assert_eq!(
        relay_event(&first_batch.events[0]),
        &ClientRelayEvent::ResultReviewRelayed(first_relayed.clone())
    );
    assert_eq!(
        p.reader.load_events(relay_stream).await.unwrap(),
        first_batch.events
    );
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    assert_eq!(
        p.reader.load_events(decision).await.unwrap(),
        decision_events
    );
    assert_eq!(
        p.reader.load_events(official).await.unwrap(),
        official_events
    );

    // The same command replays its receipt without a commit; the same
    // command id with another date conflicts; a non-member, a stale preview
    // (version or standing) and dates outside the officialization day and
    // the recording are refused; none of them attempts a commit.
    let batches = observed.count();
    let ledger = replay(&p, "client_relay_result_review: replay").await;
    assert_eq!(
        commands
            .relay(None, member, 0x6A733, current_today)
            .await
            .expect("client_relay_result_review: replay"),
        first
    );
    let refusals = [
        (
            member,
            0x6A733,
            Relay {
                relayed_on: TODAY + DAY_MICROS,
                ..current_today
            },
            WorkbenchError::Conflict,
        ),
        (OUTSIDER, 0x6A734, current_today, WorkbenchError::NotFound),
        (
            owner,
            0x6A735,
            Relay {
                official_version: 2,
                ..current_today
            },
            WorkbenchError::Conflict,
        ),
        (
            owner,
            0x6A736,
            Relay {
                standing: under_reconsideration(),
                ..current_today
            },
            WorkbenchError::Conflict,
        ),
        (
            owner,
            0x6A737,
            Relay {
                relayed_on: YESTERDAY,
                ..current_today
            },
            WorkbenchError::Invalid(crate::services::refusal::Refuse::code(
                &ClientRelayError::RelayedBeforeOfficialization,
            )),
        ),
        (
            owner,
            0x6A738,
            Relay {
                relayed_on: TODAY + 2 * DAY_MICROS,
                ..current_today
            },
            WorkbenchError::Invalid(crate::services::refusal::Refuse::code(
                &ClientRelayError::ResultRelayedAfterRecording,
            )),
        ),
    ];
    for (who, command, relay, error) in refusals {
        assert_eq!(
            commands
                .relay(None, who, command, relay)
                .await
                .map(|receipt| numbers(&receipt)),
            Err(error),
            "client_relay_result_review: refusal {command:#x}"
        );
    }
    nothing_written(
        &p,
        &observed,
        batches,
        &ledger,
        "client_relay_result_review: replay and refusals",
    )
    .await;

    // A relay judged on a snapshot taken before a reconsideration opened on
    // the official stream conflicts on that stream and writes nothing.
    let pinned = commands.snapshot().await;
    let mut opening = batch(owner, 0x6A760, &[(official, 1, 1)]);
    opening.content_writes.clear();
    let first_opening = ReconsiderationOpened {
        reconsideration: 1,
        topic_id: TOPIC,
        decision_id: decision,
        official_version: 1,
        official_event_id,
        agreed_topic_version: 4,
        topic_version: OPENED_AT,
        causes: vec![crate::ChangeCause {
            kind: crate::ChangeCauseKind::MaterialRevised,
            target: crate::ChangeTarget::Material {
                id: Uuid::from_u128(0x6A7A0),
            },
            event_id: fixture_uuid(0x6A7A1),
        }],
    };
    officialization_events(
        &mut opening,
        vec![DomainEvent::Reconsideration(
            ReconsiderationEvent::ReconsiderationOpened(first_opening),
        )],
    );
    p.commit
        .commit(opening)
        .await
        .expect("client_relay_result_review: competing reconsideration");
    let ledger = replay(&p, "client_relay_result_review: official conflict").await;
    assert_eq!(
        commands
            .relay(Some(pinned), member, 0x6A739, current_today)
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(
        declarations(&failed),
        [(TOPIC, 4), (relay_stream, 1), (official, 1)]
    );
    conflicted(&p, &failed, &ledger).await;

    // Judged on a fresh snapshot, the current preview is stale; the preview
    // under reconsideration 1 is recorded with that standing.
    let batches = observed.count();
    assert_eq!(
        commands
            .relay(None, member, 0x6A739, current_today)
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    nothing_written(
        &p,
        &observed,
        batches,
        &ledger,
        "client_relay_result_review: stale standing",
    )
    .await;
    let reconsidered = Relay {
        standing: under_reconsideration(),
        channel: ClientChannel::Call,
        ..current_today
    };
    let second = commands
        .relay(None, owner, 0x6A73A, reconsidered)
        .await
        .expect("client_relay_result_review: relay under reconsideration");
    assert_eq!(numbers(&second), (2, 1));
    let second_batch = observed.last();
    assert_eq!(
        declarations(&second_batch),
        [(TOPIC, 4), (relay_stream, 1), (official, 2)]
    );
    assert_header(&second_batch, owner, 0x6A73A);
    assert_eq!(
        second_batch.idempotency.request_digest,
        result_digest(1, under_reconsideration(), 1, TODAY)
    );
    let second_relayed = ResultReviewRelayed {
        result_relay: 2,
        standing: under_reconsideration(),
        channel: ClientChannel::Call,
        relayer: owner,
        ..first_relayed.clone()
    };
    assert_eq!(
        relay_event(&second_batch.events[0]),
        &ClientRelayEvent::ResultReviewRelayed(second_relayed.clone())
    );
    let relay_events = p.reader.load_events(relay_stream).await.unwrap();
    assert_eq!(
        relay_events,
        [first_batch.events.clone(), second_batch.events.clone()].concat()
    );
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);
    replay(&p, "client_relay_result_review: gap free")
        .await
        .validate_gap_free()
        .unwrap();
    let state = fold_client_relay(&commands.snapshot().await).unwrap();
    assert_eq!(state.version, 2);
    assert_eq!(
        state
            .result_relays
            .iter()
            .map(|record| (record.event_id, record.relayed.clone()))
            .collect::<Vec<_>>(),
        [
            (relay_events[0].header.event_id, first_relayed.clone()),
            (relay_events[1].header.event_id, second_relayed.clone()),
        ]
    );
    assert_eq!(
        state
            .latest_result_relay()
            .map(|record| record.relayed.result_relay),
        Some(2)
    );
    assert_eq!(state.result_relays_of(1).count(), 2);
    assert!(state.questions.is_empty() && state.statements.is_empty());
    assert!(state.relays.is_empty() && state.no_responses.is_empty());

    // Every current member reads the same S-11 result review (but its read
    // time) and the same S-02 latest client relay.
    let reconsidered_wire = Some(OfficialAgreementStateWire::UnderReconsideration {
        reconsideration: 1,
        since_topic_version: OPENED_AT,
    });
    let expected_official = ClientRelayOfficialWire {
        official_version: 1,
        wording_version: 1,
        topic_version: 4,
        wording: WORDING.into(),
        conditions: Some(CONDITIONS.into()),
        uncertainty: None,
        agreement: reconsidered_wire,
        officialized_at_micros: officialized_at,
    };
    let expected_relays = vec![
        ResultRelayWire {
            result_relay: 2,
            official_version: 1,
            wording_version: 1,
            official_topic_version: 4,
            agreement: reconsidered_wire,
            currency: ResultRelayCurrencyWire::Current,
            wording: WORDING.into(),
            conditions: Some(CONDITIONS.into()),
            uncertainty: None,
            channel: ClientChannelWire::Call,
            relayed_on_micros: TODAY,
            relayer: OWNER_HANDLE.into(),
            topic_version: 4,
            recorded_at_micros: relay_events[1].header.recorded_at,
            reviews: vec![],
        },
        ResultRelayWire {
            result_relay: 1,
            official_version: 1,
            wording_version: 1,
            official_topic_version: 4,
            agreement: None,
            currency: ResultRelayCurrencyWire::ReconsideredSince {
                reconsideration: 1,
                since_topic_version: OPENED_AT,
            },
            wording: WORDING.into(),
            conditions: Some(CONDITIONS.into()),
            uncertainty: None,
            channel: ClientChannelWire::Email,
            relayed_on_micros: TODAY,
            relayer: MEMBER_HANDLE.into(),
            topic_version: 4,
            recorded_at_micros: relay_events[0].header.recorded_at,
            reviews: vec![],
        },
    ];
    let expected_latest = OfficialClientRelayWire {
        result_relay: 2,
        official_version: 1,
        relayed_on_micros: TODAY,
        agreement: reconsidered_wire,
        currency: ResultRelayCurrencyWire::Current,
    };
    let mut reads = Vec::new();
    for viewer in [owner, member] {
        let (mut read, position) = commands.s11().read_reflected(viewer, TOPIC).await.unwrap();
        read.read_at_micros = 0;
        assert_eq!(read.official.as_ref(), Some(&expected_official));
        assert_eq!(read.result_relays, expected_relays);
        reads.push((read, position));
        let (official_read, _) = commands.s02().read_reflected(viewer, TOPIC).await.unwrap();
        assert_eq!(
            official_read.latest_client_relay.as_ref(),
            Some(&expected_latest)
        );
    }
    assert_eq!(
        reads[0], reads[1],
        "client_relay_result_review: every member reads alike"
    );
    assert_eq!(
        commands
            .s11()
            .read_reflected(OUTSIDER, TOPIC)
            .await
            .map(|(read, _)| read.result_relays.len()),
        Err(WorkbenchError::NotFound)
    );

    // A member removed after the judged snapshot cannot commit: the topic
    // stream expectation conflicts and nothing is written; the removed
    // member's earlier relay is then refused before any replay.
    let pinned = commands.snapshot().await;
    let mut removal = batch(owner, 0x6A770, &[(TOPIC, 4, 1)]);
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
        .expect("client_relay_result_review: competing removal");
    let ledger = replay(&p, "client_relay_result_review: membership conflict").await;
    assert_eq!(
        commands
            .relay(Some(pinned), member, 0x6A73B, reconsidered)
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert_eq!(
        declarations(&failed),
        [(TOPIC, 4), (relay_stream, 2), (official, 2)]
    );
    conflicted(&p, &failed, &ledger).await;
    let batches = observed.count();
    assert_eq!(
        commands
            .relay(None, member, 0x6A733, current_today)
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::NotFound),
        "client_relay_result_review: a removed member's retry is not replayed"
    );
    nothing_written(
        &p,
        &observed,
        batches,
        &ledger,
        "client_relay_result_review: replay authorized",
    )
    .await;
    assert_eq!(p.reader.load_events(relay_stream).await.unwrap().len(), 2);

    // Every reachable fault rolls back the whole batch and its receipt; the
    // recovered command then replays without another commit. A result relay
    // writes no body, so it has no content write stage.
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
        assert_eq!(
            committing
                .officialize(owner, 0x6A781)
                .await
                .expect("client_relay_result_review: fault officialization"),
            1
        );
        assert_eq!(
            capturing
                .relay(None, member, 0x6A782, current_today)
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let relayed = capture.last();
        assert_eq!((relayed.events.len(), relayed.content_writes.len()), (1, 0));
        assert_eq!(
            declarations(&relayed),
            [(TOPIC, 4), (relay_stream, 0), (official, 1)]
        );
        if stage == CommitStage::ContentWrite {
            p.commit
                .commit(relayed.clone())
                .await
                .expect("client_relay_result_review: a relay has no content-write stage");
        } else {
            rolled_back(h, &p, &relayed, stage).await;
        }
        let captured = capture.count();
        assert_eq!(
            capturing
                .relay(None, member, 0x6A782, current_today)
                .await
                .map(|receipt| numbers(&receipt)),
            Ok((1, 1)),
            "client_relay_result_review fault_{stage:?}: the recovered relay replays"
        );
        assert_eq!(capture.count(), captured);
        for (stream, stored) in [
            (relay_stream, 1),
            (TOPIC, 4),
            (decision, 1),
            (official, 1),
            (OWNER_AGREE, 1),
            (MEMBER_AGREE, 1),
        ] {
            assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
        }
        replay(&p, "client_relay_result_review: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "client_relay_result_review: no_official relayed attributed replay digest_conflict not_member stale_version stale_standing date_bounds official_conflict reconsidered_relay reads_alike latest_client_relay membership_conflict replay_authorized rollback\n",
    );
}
