// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 6 client review response persistence scenario.

use super::officialization::officialization_events;
use super::*;

/// Epic 6 entry 8: a member records the client's explicit review response to
/// one result relay. It is a nested arm of the one client relay stream,
/// attributed to the topic workbench; an unmarked response declares the
/// topic, relay and cited material streams (never the official stream) and
/// writes the relay stream only, while a marked change request advances the
/// topic and opens reconsideration in the same batch. Replays, a mismatched
/// retry, a non-member, refused evidence, a stale replacement, someone
/// else's correction, a relay-stream write after the judged snapshot, an
/// officialization after it (which does not conflict) and every commit
/// fault behave the same on every backend, and every current member reads
/// the same responses and client review status.
pub(super) async fn client_relay_review(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        client_relay_stream_id, execution_stream_id, fold_client_relay, officialize_decision,
        record_client_review, record_result_review_relay, ChangeCause, ChangeCauseKind,
        ChangeTarget, ClientChannel, ClientContextMark, ClientContextTarget, ClientRelayError,
        ClientRelayEvent, ClientRelayService, ClientReviewOutcome, ClientReviewOutcomeKind,
        ClientReviewReceipt, ClientReviewRecorded, ClientReviewReplaces,
        ClientReviewReplacesRequest, MaterialCitation, OfficialContentService,
        OfficializeDecisionRequest, ReconsiderationEvent, RecordClientReviewRequest,
        RecordResultReviewRelayRequest, RelayedOfficialStanding, ResultReviewRelayed,
        TopicCommandPorts,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{
        ClientReviewEvidenceCandidateWire, ClientReviewEvidenceWire, ClientReviewOutcomeWire,
        ClientReviewReplacedByWire, ClientReviewReplacementKindWire, ClientReviewReplacesWire,
        LatestClientReviewWire, ResultRelayCurrencyWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x6A800);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x6A810);
    const MEMBER_AGREE: Uuid = Uuid::from_u128(0x6A811);
    /// The topic-members material every member can see.
    const EVIDENCE: Uuid = Uuid::from_u128(0x6A880);
    /// The owner's only-me material.
    const PRIVATE: Uuid = Uuid::from_u128(0x6A881);
    const OUTSIDER: Uuid = Uuid::from_u128(0x6A8FF);
    const OWNER_HANDLE: &str = "review_owner";
    const MEMBER_HANDLE: &str = "review_member";
    const WORDING: &str = "Adopt the written-decision pilot";
    const EVIDENCE_TITLE: &str = "Client mail";
    const QUOTE: &str = "We accept the pilot as written.";
    const SPEAKER: &str = "Ms. Han, client PM";
    const CONDITIONS: &str = "Only after the audit.";
    const REASON: &str = "Misheard the outcome.";
    const NOW_MILLIS: i64 = 1_762_300_000_000;
    const NOW_MICROS: i64 = NOW_MILLIS * 1_000;
    /// 2025-11-04 00:00 UTC, the fixed clock's day: the officialization and
    /// relay day.
    const TODAY: i64 = 1_762_214_400_000_000;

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
            content_id: Uuid::from_u128(0x6A820 + counter),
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
    fn reviewed(recorded: &RecordedDomainEvent) -> &ClientReviewRecorded {
        match &recorded.event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientReviewRecorded(reviewed)) => reviewed,
            other => panic!("client_relay_review: not a client review: {other:?}"),
        }
    }
    fn numbers(receipt: &ClientReviewReceipt) -> (u64, u64, u64) {
        (
            receipt.review,
            receipt.result_relay,
            receipt.official_version,
        )
    }
    fn evidence(material_id: Uuid, version: u64) -> Option<MaterialCitation> {
        Some(MaterialCitation {
            material_id,
            version,
        })
    }
    /// The response event of a batch: first, on the relay stream, caused
    /// and correlated by the command key, the principal as actor, its
    /// canonical payload, attributed to the topic; no topic-wide guard.
    fn assert_header(candidate: &CommitBatch, who: Uuid, command: u128) {
        assert!(candidate.topic_guard.is_none());
        assert!(candidate.attachment_writes.is_empty());
        let recorded = &candidate.events[0];
        assert_eq!(recorded.header.stream_id, client_relay_stream_id(TOPIC));
        assert_eq!(recorded.header.causation_id, fixture_uuid(command));
        assert_eq!(recorded.header.correlation_id, fixture_uuid(command));
        assert_eq!(recorded.header.actor, human(who).actor);
        assert_eq!(recorded.header.recorded_at, NOW_MICROS);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
        assert_eq!(
            candidate.idempotency.key,
            IdempotencyKey {
                principal_id: who,
                command_type: "RecordClientReview".into(),
                scope_marker: TOPIC.to_string(),
                key: fixture_uuid(command),
            }
        );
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
    /// One client review response as the request carries it, beside the
    /// fixed words and speaker.
    #[derive(Clone)]
    struct Review {
        result_relay: u64,
        outcome: ClientReviewOutcomeKind,
        conditions: Option<&'static str>,
        evidence: Option<MaterialCitation>,
        replaces: Option<ClientReviewReplacesRequest>,
        changes: Vec<ClientContextMark>,
    }
    fn review(outcome: ClientReviewOutcomeKind) -> Review {
        Review {
            result_relay: 1,
            outcome,
            conditions: None,
            evidence: None,
            replaces: None,
            changes: Vec::new(),
        }
    }
    /// The real officialization, result relay and client review commands
    /// and the S-11 and S-02 reads, all over the named workbench.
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
        async fn relay(&self, who: Uuid, command: u128) -> Result<u64, WorkbenchError> {
            let reads = self.named(None);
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
                    official_version: 1,
                    standing: RelayedOfficialStanding::Current,
                    channel: ClientChannel::Email,
                    relayed_on_micros: TODAY,
                },
            )
            .await
            .map(|receipt| receipt.result_relay)
        }
        async fn review(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            who: Uuid,
            command: u128,
            review: Review,
        ) -> Result<ClientReviewReceipt, WorkbenchError> {
            let reads = self.named(pinned);
            record_client_review(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                RecordClientReviewRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    result_relay: review.result_relay,
                    outcome: review.outcome,
                    conditions: review.conditions.map(Into::into),
                    quote: QUOTE.into(),
                    speaker: SPEAKER.into(),
                    channel: ClientChannel::Meeting,
                    source_time_micros: TODAY,
                    evidence: review.evidence,
                    replaces: review.replaces,
                    changes: review.changes,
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
    /// shape (account-backed principals only), with a topic-members material
    /// and an only-me material the owner registered: the owner opens the
    /// topic, admits the member and relates both; the owner proposes wording
    /// v1; both related members agree on v1.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x6A850,
            &[
                (TOPIC, 0, 4),
                (EVIDENCE, 0, 1),
                (PRIVATE, 0, 1),
                (decision, 0, 1),
                (OWNER_AGREE, 0, 1),
                (MEMBER_AGREE, 0, 1),
            ],
        );
        seed.content_writes = [
            "Client review pilot",
            "Decide the pilot",
            "Takes part in the pilot",
            WORDING,
            "Agreed on the pilot",
            EVIDENCE_TITLE,
            "The client wrote that they accept the pilot.",
            "My private notes",
            "Not for the team yet.",
        ]
        .into_iter()
        .enumerate()
        .map(|(counter, body)| ContentWrite {
            reference: reference(counter as u128),
            body: body.into(),
        })
        .collect();
        let material = |material_id: Uuid, title: u128, audience: crate::MaterialAudience| {
            DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                schema_version: 1,
                material_id,
                topic_id: TOPIC,
                title: reference(title),
                body: reference(title + 1),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience,
                registered_by: owner,
                attachment: None,
                offline: None,
                connector: None,
            })
        };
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
                reason: reference(4),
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
                material(EVIDENCE, 5, crate::MaterialAudience::TopicMembers),
                material(PRIVATE, 7, crate::MaterialAudience::Registrant),
                DomainEvent::DecisionProposed(crate::DecisionProposed {
                    schema_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    topic_version: 4,
                    wording: reference(3),
                    conditions: None,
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
            .expect("client_relay_review: seed");
    }
    /// A fault at `stage` leaves nothing of `candidate`: every declared stream
    /// stays at its declared version, with no body or receipt; the same batch
    /// then commits once and its retry returns the same receipt.
    async fn rolled_back(
        h: &impl PersistenceHarness,
        p: &PersistencePorts,
        candidate: &CommitBatch,
        stage: CommitStage,
    ) {
        let before = replay(p, "client_relay_review: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "client_relay_review fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "client_relay_review: rollback").await.events,
            before.events,
            "client_relay_review fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "client_relay_review fault_{stage:?}: no partial stream"
            );
        }
        for write in &candidate.content_writes {
            assert_eq!(
                p.content.get(&write.reference).await.unwrap(),
                None,
                "client_relay_review fault_{stage:?}: no body"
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
            "client_relay_review fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("client_relay_review: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("client_relay_review: retry"),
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
            replay(p, "client_relay_review: refused").await.events,
            ledger.events,
            "{label}: nothing written"
        );
    }
    /// A committed batch that conflicted left nothing: the ledger is as
    /// before and the command has no receipt.
    async fn conflicted(p: &PersistencePorts, failed: &CommitBatch, ledger: &ReplayBatch) {
        assert_eq!(
            replay(p, "client_relay_review: conflict").await.events,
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
    let execution = execution_stream_id(TOPIC);
    let relay_stream = client_relay_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    let accepted = Review {
        evidence: evidence(EVIDENCE, 1),
        ..review(ClientReviewOutcomeKind::Accepted)
    };

    // Topic version 4 with both materials; the owner officializes wording v1
    // and the member relays official version 1 today, both with the real
    // commands.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x6AA00, 0x6AA00);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    assert_eq!(
        commands
            .officialize(owner, 0x6A831)
            .await
            .expect("client_relay_review: officialize"),
        1
    );
    assert_eq!(
        commands
            .relay(member, 0x6A832)
            .await
            .expect("client_relay_review: relay"),
        1
    );
    let official_events = p.reader.load_events(official).await.unwrap();
    let topic_events = p.reader.load_events(TOPIC).await.unwrap();
    assert_eq!((official_events.len(), topic_events.len()), (1, 4));

    // Before any response: no client review status and no responses; the
    // topic-members material is the only evidence candidate.
    for viewer in [owner, member] {
        let (read, _) = commands.s11().read_reflected(viewer, TOPIC).await.unwrap();
        assert_eq!(read.latest_client_review, None);
        assert!(read.result_relays[0].reviews.is_empty());
        assert_eq!(
            read.review_evidence_candidates,
            [ClientReviewEvidenceCandidateWire {
                material_id: EVIDENCE,
                version: 1,
                title: EVIDENCE_TITLE.into(),
            }]
        );
        let (official_read, _) = commands.s02().read_reflected(viewer, TOPIC).await.unwrap();
        assert_eq!(official_read.latest_client_review, None);
    }

    // The member records the client's acceptance citing the topic-members
    // material: one event on the relay stream, two bodies, the topic, relay
    // and material streams declared; the topic and official streams stay.
    let first = commands
        .review(None, member, 0x6A833, accepted.clone())
        .await
        .expect("client_relay_review: accepted");
    assert_eq!(numbers(&first), (1, 1, 1));
    assert_eq!(first.context_topic_version, None);
    let first_batch = observed.last();
    assert_eq!(
        declarations(&first_batch),
        [(TOPIC, 4), (relay_stream, 1), (EVIDENCE, 1)]
    );
    assert_header(&first_batch, member, 0x6A833);
    assert_eq!(first_batch.events.len(), 1);
    assert_eq!(
        first_batch
            .content_writes
            .iter()
            .map(|write| write.body.as_str())
            .collect::<Vec<_>>(),
        [QUOTE, SPEAKER]
    );
    let mut hasher = Sha256::new();
    hasher.update(b"client-review-v1");
    hasher.update(TOPIC.as_bytes());
    hasher.update(1u64.to_be_bytes());
    hasher.update([0u8, 0u8]);
    for text in [QUOTE, SPEAKER] {
        hasher.update((text.len() as u64).to_be_bytes());
        hasher.update(text.as_bytes());
    }
    hasher.update([0u8]);
    hasher.update(TODAY.to_be_bytes());
    hasher.update([1u8]);
    hasher.update(EVIDENCE.as_bytes());
    hasher.update(1u64.to_be_bytes());
    hasher.update([0u8]);
    hasher.update(0u64.to_be_bytes());
    let digest: [u8; 32] = hasher.finalize().into();
    assert_eq!(first_batch.idempotency.request_digest, digest);
    let quote = first_batch.content_writes[0].reference.clone();
    let first_recorded = ClientReviewRecorded {
        review: 1,
        // The review id is issued just before the words.
        review_id: Uuid::from_u128(quote.content_id.as_u128() - 1),
        topic_id: TOPIC,
        topic_version: 4,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcome::Accepted,
        quote,
        speaker: first_batch.content_writes[1].reference.clone(),
        channel: ClientChannel::Meeting,
        source_time_micros: TODAY,
        evidence: evidence(EVIDENCE, 1),
        replaces: None,
        changes: None,
        recorder: member,
    };
    assert_eq!(reviewed(&first_batch.events[0]), &first_recorded);
    let relay_events = p.reader.load_events(relay_stream).await.unwrap();
    assert_eq!(relay_events.len(), 2);
    assert_eq!(relay_events[1], first_batch.events[0]);
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    assert_eq!(
        p.reader.load_events(official).await.unwrap(),
        official_events
    );

    // The same command replays its receipt without a commit; the same
    // command id with another outcome conflicts; a non-member, an only-me
    // material, an unknown material, a missing replacement and someone
    // else's correction are refused; none of them attempts a commit.
    let batches = observed.count();
    let ledger = replay(&p, "client_relay_review: replay").await;
    assert_eq!(
        commands
            .review(None, member, 0x6A833, accepted.clone())
            .await
            .expect("client_relay_review: replay"),
        first
    );
    let correction = |who_reason: &'static str| Review {
        replaces: Some(ClientReviewReplacesRequest::Correction {
            review: 1,
            reason: who_reason.into(),
        }),
        ..review(ClientReviewOutcomeKind::NotAccepted)
    };
    let no_such_evidence = WorkbenchError::Invalid(crate::services::refusal::Refuse::code(
        &ClientRelayError::NoSuchEvidence,
    ));
    let later = |review_number: u64, outcome: ClientReviewOutcomeKind| Review {
        replaces: Some(ClientReviewReplacesRequest::LaterResponse {
            review: review_number,
        }),
        ..review(outcome)
    };
    let refusals = [
        (
            member,
            0x6A833,
            Review {
                outcome: ClientReviewOutcomeKind::NotAccepted,
                ..accepted.clone()
            },
            WorkbenchError::Conflict,
        ),
        (
            OUTSIDER,
            0x6A834,
            accepted.clone(),
            WorkbenchError::NotFound,
        ),
        (
            member,
            0x6A835,
            Review {
                evidence: evidence(PRIVATE, 1),
                ..later(1, ClientReviewOutcomeKind::Accepted)
            },
            no_such_evidence.clone(),
        ),
        (
            owner,
            0x6A836,
            Review {
                evidence: evidence(Uuid::from_u128(0x6A8EE), 1),
                ..later(1, ClientReviewOutcomeKind::Accepted)
            },
            no_such_evidence,
        ),
        (
            owner,
            0x6A837,
            review(ClientReviewOutcomeKind::NotAccepted),
            WorkbenchError::Conflict,
        ),
        (
            owner,
            0x6A838,
            correction(REASON),
            WorkbenchError::Invalid(crate::services::refusal::Refuse::code(
                &ClientRelayError::NotTheReviewRecorder,
            )),
        ),
    ];
    for (who, command, attempt, error) in refusals {
        assert_eq!(
            commands
                .review(None, who, command, attempt)
                .await
                .map(|receipt| numbers(&receipt)),
            Err(error),
            "client_relay_review: refusal {command:#x}"
        );
    }
    nothing_written(
        &p,
        &observed,
        batches,
        &ledger,
        "client_relay_review: replay and refusals",
    )
    .await;

    // The member corrects their own record as an acceptance with conditions:
    // four bodies, no material stream, the first response replaced.
    let second = commands
        .review(
            None,
            member,
            0x6A839,
            Review {
                outcome: ClientReviewOutcomeKind::ConditionallyAccepted,
                conditions: Some(CONDITIONS),
                ..correction(REASON)
            },
        )
        .await
        .expect("client_relay_review: correction");
    assert_eq!(numbers(&second), (2, 1, 1));
    let second_batch = observed.last();
    assert_eq!(declarations(&second_batch), [(TOPIC, 4), (relay_stream, 2)]);
    assert_header(&second_batch, member, 0x6A839);
    assert_eq!(
        second_batch
            .content_writes
            .iter()
            .map(|write| write.body.as_str())
            .collect::<Vec<_>>(),
        [QUOTE, SPEAKER, CONDITIONS, REASON]
    );
    let second_recorded = reviewed(&second_batch.events[0]);
    assert_eq!(
        second_recorded.outcome,
        ClientReviewOutcome::ConditionallyAccepted {
            conditions: second_batch.content_writes[2].reference.clone()
        }
    );
    assert_eq!(
        second_recorded.replaces,
        Some(ClientReviewReplaces::Correction {
            review: 1,
            reason: second_batch.content_writes[3].reference.clone()
        })
    );

    // The owner records the client's later change request and marks the
    // decision: the same batch advances the topic and opens reconsideration
    // 1 on the official stream with the response as its cause.
    let third = commands
        .review(
            None,
            owner,
            0x6A83A,
            Review {
                changes: vec![ClientContextMark::Decision { version: 1 }],
                ..later(2, ClientReviewOutcomeKind::ChangeRequested)
            },
        )
        .await
        .expect("client_relay_review: marked change request");
    assert_eq!(numbers(&third), (3, 1, 1));
    assert_eq!(third.context_topic_version, Some(5));
    let third_batch = observed.last();
    assert_eq!(
        declarations(&third_batch),
        [
            (TOPIC, 4),
            (relay_stream, 3),
            (decision, 1),
            (official, 1),
            (execution, 0)
        ]
    );
    assert_header(&third_batch, owner, 0x6A83A);
    let third_recorded = reviewed(&third_batch.events[0]).clone();
    let review_event = third_batch.events[0].header.event_id;
    assert_eq!(
        third_recorded.changes,
        Some(vec![ClientContextTarget::Decision {
            id: decision,
            version: 1
        }])
    );
    let cause = ChangeCause {
        kind: ChangeCauseKind::ClientReviewRecorded,
        target: ChangeTarget::ClientReview {
            id: third_recorded.review_id,
        },
        event_id: review_event,
    };
    assert_eq!(
        third_batch
            .events
            .iter()
            .map(|event| (event.header.stream_id, event.header.causation_id))
            .collect::<Vec<_>>(),
        [
            (relay_stream, fixture_uuid(0x6A83A)),
            (TOPIC, review_event),
            (official, review_event)
        ]
    );
    match &third_batch.events[1].event {
        DomainEvent::TopicContextAdvanced(advanced) => {
            assert_eq!(advanced.cause.as_ref(), Some(&cause));
            assert_eq!(
                (advanced.material_id, advanced.material_version),
                (None, None)
            );
            assert_eq!(advanced.advanced_by, owner);
        }
        other => panic!("client_relay_review: not an advance: {other:?}"),
    }
    match &third_batch.events[2].event {
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(opened)) => {
            assert_eq!(opened.reconsideration, 1);
            assert_eq!(opened.topic_version, 5);
            assert_eq!(opened.causes.as_slice(), std::slice::from_ref(&cause));
        }
        other => panic!("client_relay_review: not a reconsideration: {other:?}"),
    }
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap().len(), 5);
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);

    // Every current member reads the same responses and client review
    // status (but the read time); the S-02 status is the same, from the
    // relay records alone.
    let relay_events = p.reader.load_events(relay_stream).await.unwrap();
    let state = fold_client_relay(&commands.snapshot().await).unwrap();
    assert_eq!(
        state
            .client_review_for(1)
            .map(|record| record.recorded.review),
        Some(3)
    );
    let expected_latest = LatestClientReviewWire {
        review: 3,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcomeWire::ChangeRequested,
        source_time_micros: TODAY,
        currency: ResultRelayCurrencyWire::ReconsideredSince {
            reconsideration: 1,
            since_topic_version: 5,
        },
    };
    let mut reads = Vec::new();
    for viewer in [owner, member] {
        let (mut read, _) = commands.s11().read_reflected(viewer, TOPIC).await.unwrap();
        read.read_at_micros = 0;
        assert_eq!(read.latest_client_review, Some(expected_latest));
        let reviews = &read.result_relays[0].reviews;
        assert_eq!(
            reviews.iter().map(|wire| wire.review).collect::<Vec<_>>(),
            [1, 2, 3]
        );
        assert_eq!(
            reviews[0].evidence,
            Some(ClientReviewEvidenceWire {
                title: EVIDENCE_TITLE.into(),
                version: 1,
                current_version: 1,
                available: true,
            })
        );
        assert_eq!(reviews[0].recorder, MEMBER_HANDLE);
        assert_eq!(
            reviews[0].recorded_at_micros,
            relay_events[1].header.recorded_at
        );
        assert_eq!(
            reviews[0].replaced_by,
            Some(ClientReviewReplacedByWire {
                review: 2,
                kind: ClientReviewReplacementKindWire::Correction,
            })
        );
        assert_eq!(
            reviews[1].replaces,
            Some(ClientReviewReplacesWire {
                review: 1,
                kind: ClientReviewReplacementKindWire::Correction,
                reason: Some(REASON.into()),
            })
        );
        assert_eq!(reviews[1].conditions.as_deref(), Some(CONDITIONS));
        assert_eq!(
            reviews[1].replaced_by,
            Some(ClientReviewReplacedByWire {
                review: 3,
                kind: ClientReviewReplacementKindWire::LaterResponse,
            })
        );
        assert_eq!(reviews[2].recorder, OWNER_HANDLE);
        assert_eq!(reviews[2].replaced_by, None);
        let change = reviews[2].context_change.as_ref().expect("marked change");
        assert_eq!((change.topic_version, change.targets.len()), (5, 1));
        reads.push(read);
        let (official_read, _) = commands.s02().read_reflected(viewer, TOPIC).await.unwrap();
        assert_eq!(official_read.latest_client_review, Some(expected_latest));
    }
    assert_eq!(
        reads[0], reads[1],
        "client_relay_review: every member reads alike"
    );

    // A response judged on a snapshot taken before another relay-stream
    // write conflicts on the relay stream and writes nothing.
    let pinned = commands.snapshot().await;
    let mut other_relay = batch(owner, 0x6A860, &[(relay_stream, 4, 1)]);
    other_relay.content_writes.clear();
    officialization_events(
        &mut other_relay,
        vec![DomainEvent::ClientRelay(
            ClientRelayEvent::ResultReviewRelayed(ResultReviewRelayed {
                result_relay: 2,
                topic_id: TOPIC,
                topic_version: 5,
                official_event_id: official_events[0].header.event_id,
                official_version: 1,
                wording_version: 1,
                official_topic_version: 4,
                standing: RelayedOfficialStanding::UnderReconsideration {
                    reconsideration: 1,
                    since_topic_version: 5,
                },
                channel: ClientChannel::Call,
                relayed_on_micros: TODAY,
                relayer: owner,
            }),
        )],
    );
    p.commit
        .commit(other_relay)
        .await
        .expect("client_relay_review: competing relay");
    let ledger = replay(&p, "client_relay_review: relay conflict").await;
    let not_accepted = later(3, ClientReviewOutcomeKind::NotAccepted);
    assert_eq!(
        commands
            .review(Some(pinned), member, 0x6A83B, not_accepted.clone())
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert_eq!(declarations(&failed), [(TOPIC, 5), (relay_stream, 4)]);
    conflicted(&p, &failed, &ledger).await;

    // An officialization committed after the judged snapshot does not
    // conflict an unmarked response, which never declares the official
    // stream: the response to the relay of the past official version 1
    // commits and stays bound to it.
    let pinned = commands.snapshot().await;
    let mut reofficialized = batch(owner, 0x6A870, &[(official, 2, 1)]);
    reofficialized.content_writes.clear();
    officialization_events(
        &mut reofficialized,
        vec![DomainEvent::DecisionOfficialized(
            crate::DecisionOfficialized {
                schema_version: 1,
                official_version: 2,
                decision_id: decision,
                topic_id: TOPIC,
                wording_version: 1,
                topic_version: 5,
                wording: reference(3),
                conditions: None,
                uncertainty: None,
                agreements: Vec::new(),
                officialized_by: owner,
            },
        )],
    );
    p.commit
        .commit(reofficialized)
        .await
        .expect("client_relay_review: competing officialization");
    let fourth = commands
        .review(Some(pinned), member, 0x6A83B, not_accepted)
        .await
        .expect("client_relay_review: past version response");
    assert_eq!(numbers(&fourth), (4, 1, 1));
    assert_eq!(
        declarations(&observed.last()),
        [(TOPIC, 5), (relay_stream, 5)]
    );
    let state = fold_client_relay(&commands.snapshot().await).unwrap();
    assert_eq!(
        state
            .client_review_for(2)
            .map(|record| (record.recorded.review, record.recorded.official_version)),
        Some((4, 1))
    );
    assert_eq!(state.reviews.len(), 4);
    replay(&p, "client_relay_review: gap free")
        .await
        .validate_gap_free()
        .unwrap();

    // Every reachable fault rolls back the whole batch, its bodies and its
    // receipt; the recovered command then replays without another commit.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x6AB00, 0x6AB00);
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
            .officialize(owner, 0x6A881)
            .await
            .expect("client_relay_review: fault officialization");
        committing
            .relay(member, 0x6A882)
            .await
            .expect("client_relay_review: fault relay");
        assert_eq!(
            capturing
                .review(None, member, 0x6A883, accepted.clone())
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let candidate = capture.last();
        assert_eq!(
            (candidate.events.len(), candidate.content_writes.len()),
            (1, 2)
        );
        assert_eq!(
            declarations(&candidate),
            [(TOPIC, 4), (relay_stream, 1), (EVIDENCE, 1)]
        );
        rolled_back(h, &p, &candidate, stage).await;
        let captured = capture.count();
        assert_eq!(
            capturing
                .review(None, member, 0x6A883, accepted.clone())
                .await
                .map(|receipt| numbers(&receipt)),
            Ok((1, 1, 1)),
            "client_relay_review fault_{stage:?}: the recovered response replays"
        );
        assert_eq!(capture.count(), captured);
        for (stream, stored) in [(relay_stream, 2), (TOPIC, 4), (official, 1), (EVIDENCE, 1)] {
            assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
        }
        replay(&p, "client_relay_review: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "client_relay_review: reads_before accepted attributed digest replay digest_conflict not_member only_me_evidence unknown_evidence stale_replacement not_the_recorder correction marked_change_request reads_alike latest_client_review relay_conflict officialization_no_conflict past_version rollback\n",
    );
}
