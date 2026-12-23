// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 6 client opinion and team interpretation persistence scenario.

use super::client_relay_support::lp;
use super::officialization::officialization_events;
use super::*;
use ideapot_wire::MessageCodeWire;

/// Epic 6 entry 4: a client opinion is a client statement on the topic's
/// relay stream (kind `Opinion`, no question) in entry 1's two-stream batch,
/// sharing the statement numbers with answers. A team interpretation is a
/// claim whose `ClaimRecorded`/`ClaimReviewed` cite client statements by id
/// and wording version; a citing command also declares the relay stream at
/// the judged version (entry 5), so a relay write committed after the judged
/// snapshot conflicts it. A review without `interprets`
/// keeps the citations (no key in the payload), an empty list clears them.
/// Unknown numbers, version 0, stale versions, too many or duplicate
/// citations and a verified fact backed only by citations are refused with
/// nothing attempted; replays, a mismatched retry, every commit fault and
/// the S-11 and S-02 reads behave the same on every backend, and no claim
/// command touches a statement event or the topic stream.
pub(super) async fn client_relay_interpretation(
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
        record_client_opinion, ClientChannel, ClientOpinionReceipt, ClientRelayError,
        ClientRelayEvent, ClientRelayReceipt, ClientRelayService, ClientStatementCitation,
        ClientStatementKind, ClientStatementRecorded, PoseClientQuestionRequest,
        RecordClientAnswerRequest, RecordClientOpinionRequest, TopicCommandPorts,
        TopicWorkbenchService,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{
        ClientChannelWire, ClientInterpretationWire, ClientOpinionWire, ClientRelayWire,
        ClientStatementCandidateWire, ClientStatementCitationWire, ClientStatementKindWire,
        WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x6A400);
    const OUTSIDER: Uuid = Uuid::from_u128(0x6A4FF);
    const OWNER_HANDLE: &str = "interpretation_owner";
    const MEMBER_HANDLE: &str = "interpretation_member";
    const QUESTION: &str = "Which teams should the pilot cover first?";
    const OPINION_ONE: &str = "Honestly, we would rather start with the finance team.";
    const SPEAKER_ONE: &str = "Ms. Han, client PM";
    const ANSWER: &str = "The two sales teams first.";
    const SPEAKER_TWO: &str = "Mr. Lee, client lead";
    const OPINION_THREE: &str = "The weekly summary is the part we value most.";
    const CLAIM_P: &str = "The client prefers to start with the finance team";
    const CLAIM_Q: &str = "The client values the weekly summary";
    const NO_EVIDENCE_RECORD: MessageCodeWire = MessageCodeWire::ReadableEvidenceRequired;
    const NO_EVIDENCE_REVIEW: MessageCodeWire = MessageCodeWire::ReadableEvidenceRequired;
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
            content_id: Uuid::from_u128(0x6A420 + counter),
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
    /// Declared stream versions of a workbench command (a keyed map there).
    fn declared(candidate: &CommitBatch) -> BTreeMap<Uuid, u64> {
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
    fn contains(haystack: &[u8], needle: &[u8]) -> bool {
        haystack
            .windows(needle.len())
            .any(|window| window == needle)
    }
    fn recorded_statement(recorded: &RecordedDomainEvent) -> &ClientStatementRecorded {
        match &recorded.event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event)) => event,
            other => panic!("client_relay_interpretation: not a client statement: {other:?}"),
        }
    }
    fn claim_recorded(recorded: &RecordedDomainEvent) -> &crate::ClaimRecorded {
        match &recorded.event {
            DomainEvent::ClaimRecorded(event) => event,
            other => panic!("client_relay_interpretation: not a claim record: {other:?}"),
        }
    }
    fn claim_reviewed(recorded: &RecordedDomainEvent) -> &crate::ClaimReviewed {
        match &recorded.event {
            DomainEvent::ClaimReviewed(event) => event,
            other => panic!("client_relay_interpretation: not a claim review: {other:?}"),
        }
    }
    fn numbers(receipt: &ClientOpinionReceipt) -> (u64, Option<u64>) {
        (receipt.statement, receipt.context_topic_version)
    }
    fn relay_numbers(receipt: &ClientRelayReceipt) -> (u64, Option<u64>) {
        (receipt.question, receipt.statement)
    }
    fn invalid(error: ClientRelayError) -> Result<Uuid, WorkbenchError> {
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&error),
        ))
    }
    /// The one event of a relay command: on the relay stream, caused and
    /// correlated by the command key, the principal as actor, its canonical
    /// payload, attributed to the topic; no topic-wide guard.
    fn assert_relay_header(candidate: &CommitBatch, who: Uuid, command: u128) {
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
    /// The one event of a claim command: on the claim's own stream, caused
    /// and correlated by the command key; no topic-wide guard.
    fn assert_claim_header(candidate: &CommitBatch, who: Uuid, command: u128, claim: Uuid) {
        assert!(candidate.topic_guard.is_none());
        assert_eq!(candidate.events.len(), 1);
        let recorded = &candidate.events[0];
        assert_eq!(recorded.header.stream_id, claim);
        assert_eq!(recorded.header.causation_id, fixture_uuid(command));
        assert_eq!(recorded.header.correlation_id, fixture_uuid(command));
        assert_eq!(recorded.header.actor, human(who).actor);
        assert_eq!(recorded.header.recorded_at, NOW_MICROS);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
    }
    /// The unmarked opinion digest: its own prefix, then entry 1's answer
    /// fields without the question.
    fn opinion_digest(quote: &str, speaker: &str, channel: u8) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"client-opinion-v1");
        hasher.update(TOPIC.as_bytes());
        lp(&mut hasher, quote);
        lp(&mut hasher, speaker);
        hasher.update([channel]);
        hasher.update(SAID_ON.to_be_bytes());
        hasher.finalize().into()
    }
    fn cite(pairs: &[(u64, u64)]) -> Vec<ClientStatementCitationWire> {
        pairs
            .iter()
            .map(|&(statement, version)| ClientStatementCitationWire { statement, version })
            .collect()
    }
    fn record_claim(
        body: &str,
        interprets: Vec<ClientStatementCitationWire>,
    ) -> WorkbenchActionWire {
        WorkbenchActionWire::RecordClaim {
            body: body.into(),
            form: "Claim".into(),
            state: "Uncertainty".into(),
            evidence: Vec::new(),
            condition: None,
            scope: None,
            review_result: None,
            interprets,
        }
    }
    /// A verified fact whose only support is the cited client statements.
    fn verified_claim(interprets: Vec<ClientStatementCitationWire>) -> WorkbenchActionWire {
        WorkbenchActionWire::RecordClaim {
            body: "The client confirmed the finance start".into(),
            form: "Claim".into(),
            state: "Verified fact".into(),
            evidence: Vec::new(),
            condition: None,
            scope: None,
            review_result: Some("Checked with the client".into()),
            interprets,
        }
    }
    fn review(
        claim_id: Uuid,
        version: u64,
        state: &str,
        interprets: Option<Vec<ClientStatementCitationWire>>,
    ) -> WorkbenchActionWire {
        WorkbenchActionWire::ReviewClaim {
            claim_id,
            version,
            condition: Some("Confirm with the finance lead".into()),
            state: state.into(),
            evidence: Vec::new(),
            result: "Reviewed after the client call".into(),
            interprets,
        }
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
    /// One client opinion as the request carries it (untrimmed).
    struct Opinion {
        quote: String,
        speaker: String,
        channel: ClientChannel,
    }
    fn first_opinion() -> Opinion {
        Opinion {
            quote: format!("\n{OPINION_ONE}  "),
            speaker: format!(" {SPEAKER_ONE} "),
            channel: ClientChannel::Meeting,
        }
    }
    /// The real relay and workbench commands and the S-11 and S-02 reads,
    /// all over the named workbench.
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
        async fn opinion(
            &self,
            who: Uuid,
            command: u128,
            opinion: Opinion,
        ) -> Result<ClientOpinionReceipt, WorkbenchError> {
            let reads = self.named(None);
            record_client_opinion(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                RecordClientOpinionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    quote: opinion.quote,
                    speaker: opinion.speaker,
                    channel: opinion.channel,
                    source_time_micros: SAID_ON,
                    changes: vec![],
                },
            )
            .await
        }
        async fn pose(
            &self,
            who: Uuid,
            command: u128,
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
                    question: QUESTION.into(),
                },
            )
            .await
        }
        async fn answer(
            &self,
            who: Uuid,
            command: u128,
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
                    question: 1,
                    quote: ANSWER.into(),
                    speaker: SPEAKER_TWO.into(),
                    channel: ClientChannel::Email,
                    source_time_micros: SAID_ON,
                    changes: vec![],
                },
            )
            .await
        }
        async fn workbench(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            who: Uuid,
            command: u128,
            action: WorkbenchActionWire,
        ) -> Result<WorkbenchResultWire, WorkbenchError> {
            crate::handle_workbench(
                crate::WorkbenchCommandPorts {
                    commit: self.commit,
                    reads: Arc::new(self.named(pinned)),
                    access: self.p.access.clone(),
                    blobs: &crate::testkit::blob_memory::MemoryBlobStore::new(),
                    content_store: self.p.content.as_ref(),
                    extraction: &crate::testkit::extraction_stub::StubExtractionPort::new(),
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                WorkbenchCommandWire {
                    command_id: fixture_uuid(command),
                    topic_id: TOPIC,
                    action,
                },
            )
            .await
        }
        /// The S-11 read of both members: identical but for the read time.
        async fn relay_alike(&self) -> ClientRelayWire {
            let service = ClientRelayService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            );
            let mut reads = Vec::new();
            for viewer in [self.owner, self.member] {
                let (mut read, position) = service.read_reflected(viewer, TOPIC).await.unwrap();
                read.read_at_micros = 0;
                reads.push((read, position));
            }
            assert_eq!(
                reads[0], reads[1],
                "client_relay_interpretation: every member reads S-11 alike"
            );
            reads.remove(0).0
        }
        /// The S-02 client statement candidates and claim citations of both
        /// members, which must be identical.
        async fn workbench_alike(
            &self,
        ) -> (
            Vec<ClientStatementCandidateWire>,
            BTreeMap<Uuid, Vec<ClientStatementCitationWire>>,
        ) {
            let service = TopicWorkbenchService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            );
            let mut reads = Vec::new();
            for viewer in [self.owner, self.member] {
                let (view, _) = service.read_reflected(viewer, TOPIC).await.unwrap();
                reads.push((
                    view.client_statements,
                    view.claims
                        .into_iter()
                        .map(|claim| (claim.claim_id, claim.interprets))
                        .collect::<BTreeMap<_, _>>(),
                ));
            }
            assert_eq!(
                reads[0], reads[1],
                "client_relay_interpretation: every member reads S-02 citations alike"
            );
            reads.remove(0)
        }
    }
    /// Raw fixture at topic version 3 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates only itself.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let mut seed = batch(owner, 0x6A450, &[(TOPIC, 0, 3)]);
        seed.content_writes = [
            "Client interpretation pilot",
            "Decide the pilot scope",
            "Owns the pilot",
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
            ],
        );
        p.commit
            .commit(seed)
            .await
            .expect("client_relay_interpretation: seed");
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
        let before = replay(p, "client_relay_interpretation: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "client_relay_interpretation fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "client_relay_interpretation: rollback")
                .await
                .events,
            before.events,
            "client_relay_interpretation fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "client_relay_interpretation fault_{stage:?}: no partial stream"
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
            "client_relay_interpretation fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("client_relay_interpretation: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("client_relay_interpretation: retry"),
            receipt
        );
    }

    let relay = client_relay_stream_id(TOPIC);
    let decision = decision_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));

    // Topic version 3, the owner the only related member; nothing on the
    // relay stream yet.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let topic_events = p.reader.load_events(TOPIC).await.unwrap();
    assert_eq!(topic_events.len(), 3);
    assert!(p.reader.load_events(relay).await.unwrap().is_empty());
    let ids = FakeId::new(0x6A500, 0x6A500);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };

    // The non-related member records the client's opinion: one statement
    // event of kind `Opinion` (no question) on the relay stream, the trimmed
    // quote and speaker, the topic and relay streams declared, no topic
    // advance.
    let opined = commands
        .opinion(member, 0x6A431, first_opinion())
        .await
        .expect("client_relay_interpretation: opinion");
    assert_eq!(numbers(&opined), (1, None));
    assert!(!opined.cursor.is_empty());
    let opinion_batch = observed.last();
    assert_eq!(declarations(&opinion_batch), [(TOPIC, 3), (relay, 0)]);
    assert_eq!(
        written(&opinion_batch),
        [
            (issued(0x6A501), OPINION_ONE.to_owned()),
            (issued(0x6A502), SPEAKER_ONE.to_owned()),
        ]
    );
    assert_eq!(
        opinion_batch.idempotency.key,
        IdempotencyKey {
            principal_id: member,
            command_type: "RecordClientOpinion".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x6A431),
        }
    );
    assert_eq!(
        opinion_batch.idempotency.request_digest,
        opinion_digest(OPINION_ONE, SPEAKER_ONE, 0)
    );
    assert_relay_header(&opinion_batch, member, 0x6A431);
    let first = ClientStatementRecorded {
        statement: 1,
        statement_id: Uuid::from_u128(0x6A500),
        topic_id: TOPIC,
        topic_version: 3,
        kind: ClientStatementKind::Opinion,
        quote: issued(0x6A501),
        speaker: issued(0x6A502),
        channel: ClientChannel::Meeting,
        source_time_micros: SAID_ON,
        recorder: member,
        changes: None,
        supersedes: None,
    };
    assert_eq!(recorded_statement(&opinion_batch.events[0]), &first);
    let opinion_payload = opinion_batch.events[0].header.payload.as_bytes();
    assert!(contains(opinion_payload, b"Opinion"));
    assert!(!contains(opinion_payload, b"question"));
    assert!(!contains(opinion_payload, b"changes"));
    assert!(opinion_batch
        .events
        .iter()
        .all(|recorded| recorded.header.event_id != first.statement_id));
    assert_eq!(
        p.reader.load_events(relay).await.unwrap(),
        opinion_batch.events
    );
    for (reference, body) in [(&first.quote, OPINION_ONE), (&first.speaker, SPEAKER_ONE)] {
        assert_eq!(
            p.content.get(reference).await.unwrap().as_deref(),
            Some(body)
        );
    }
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);

    // The same command replays its receipt without a commit; the same
    // command id with another quote conflicts; a non-member is refused as
    // a missing topic; none of them attempts a commit.
    let batches = observed.count();
    let ledger = replay(&p, "client_relay_interpretation: opinion replay").await;
    assert_eq!(
        commands
            .opinion(member, 0x6A431, first_opinion())
            .await
            .expect("client_relay_interpretation: opinion replay"),
        opined
    );
    assert_eq!(
        commands
            .opinion(
                member,
                0x6A431,
                Opinion {
                    quote: "Another opinion".into(),
                    ..first_opinion()
                },
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        commands
            .opinion(OUTSIDER, 0x6A435, first_opinion())
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::NotFound)
    );
    assert_eq!(
        observed.count(),
        batches,
        "client_relay_interpretation: no commit attempted"
    );
    assert_eq!(
        replay(&p, "client_relay_interpretation: opinion replay")
            .await
            .events,
        ledger.events
    );

    // The owner keeps question 1 and records the client's answer: the
    // answer takes the next shared statement number.
    let posed = commands
        .pose(owner, 0x6A432)
        .await
        .expect("client_relay_interpretation: question");
    assert_eq!(relay_numbers(&posed), (1, None));
    let answered = commands
        .answer(owner, 0x6A433)
        .await
        .expect("client_relay_interpretation: answer");
    assert_eq!(relay_numbers(&answered), (1, Some(2)));
    let answer = recorded_statement(&observed.last().events[0]).clone();
    assert_eq!(
        (answer.statement, &answer.kind, answer.recorder),
        (2, &ClientStatementKind::Answer { question: 1 }, owner)
    );
    assert_ne!(answer.statement_id, first.statement_id);
    let relay_before = p.reader.load_events(relay).await.unwrap();
    assert_eq!(relay_before.len(), 3);

    // The owner records claim P interpreting statements 2 and 1: the
    // citations are resolved on the judged snapshot into statement ids in
    // number order; the batch is the existing claim batch (topic and claim
    // streams) plus the relay stream at the judged version (entry 5), and
    // touches no statement.
    let recorded = commands
        .workbench(
            None,
            owner,
            0x6A440,
            record_claim(CLAIM_P, cite(&[(2, 1), (1, 1)])),
        )
        .await
        .expect("client_relay_interpretation: citing claim");
    let claim_p = recorded.target_id;
    let p_batch = observed.last();
    assert_eq!(
        declared(&p_batch),
        BTreeMap::from([(TOPIC, 3), (claim_p, 0), (relay, 3)])
    );
    assert_claim_header(&p_batch, owner, 0x6A440, claim_p);
    let p_recorded = claim_recorded(&p_batch.events[0]);
    assert_eq!(
        (p_recorded.claim_id, p_recorded.contributor),
        (claim_p, owner)
    );
    assert!(p_recorded.evidence.is_empty());
    assert_eq!(
        p_recorded.interprets,
        Some(vec![
            ClientStatementCitation {
                statement_id: first.statement_id,
                version: 1,
            },
            ClientStatementCitation {
                statement_id: answer.statement_id,
                version: 1,
            },
        ])
    );
    assert!(contains(
        p_batch.events[0].header.payload.as_bytes(),
        b"interprets"
    ));
    assert_eq!(p.reader.load_events(claim_p).await.unwrap(), p_batch.events);
    assert_eq!(p.reader.load_events(relay).await.unwrap(), relay_before);

    // A review without `interprets` keeps the citations: the payload has
    // no `interprets` key; the review declares the existing claim review
    // streams only.
    commands
        .workbench(
            None,
            owner,
            0x6A441,
            review(claim_p, 1, "Conditional assumption", None),
        )
        .await
        .expect("client_relay_interpretation: review keeps citations");
    let kept = observed.last();
    assert_eq!(
        declared(&kept),
        BTreeMap::from([(TOPIC, 3), (claim_p, 1), (decision, 0)])
    );
    assert_claim_header(&kept, owner, 0x6A441, claim_p);
    assert_eq!(claim_reviewed(&kept.events[0]).interprets, None);
    assert!(!contains(
        kept.events[0].header.payload.as_bytes(),
        b"interprets"
    ));

    // Unknown numbers and version 0 are refused alike, a stale version
    // conflicts, too many or duplicate citations and a verified fact backed
    // only by citations are refused; none of them attempts a commit.
    let batches = observed.count();
    let ledger = replay(&p, "client_relay_interpretation: refused").await;
    let refused = [
        (
            record_claim(CLAIM_Q, cite(&[(999, 1)])),
            invalid(ClientRelayError::NoSuchClientStatement),
        ),
        (
            record_claim(CLAIM_Q, cite(&[(1, 0)])),
            invalid(ClientRelayError::NoSuchClientStatement),
        ),
        (
            record_claim(CLAIM_Q, cite(&[(1, 2)])),
            Err(WorkbenchError::Conflict),
        ),
        (
            record_claim(
                CLAIM_Q,
                cite(&(1..=9).map(|statement| (statement, 1)).collect::<Vec<_>>()),
            ),
            invalid(ClientRelayError::TooManyCitedStatements),
        ),
        (
            record_claim(CLAIM_Q, cite(&[(1, 1), (1, 1)])),
            invalid(ClientRelayError::DuplicateCitedStatement),
        ),
        (
            verified_claim(cite(&[(1, 1)])),
            Err(WorkbenchError::Invalid(NO_EVIDENCE_RECORD)),
        ),
        (
            review(claim_p, 2, "Uncertainty", Some(cite(&[(999, 1)]))),
            invalid(ClientRelayError::NoSuchClientStatement),
        ),
        (
            review(claim_p, 2, "Verified fact", Some(cite(&[(1, 1)]))),
            Err(WorkbenchError::Invalid(NO_EVIDENCE_REVIEW)),
        ),
    ];
    for (command, (action, expected)) in (0x6A460..).zip(refused) {
        assert_eq!(
            commands
                .workbench(None, owner, command, action)
                .await
                .map(|result| result.target_id),
            expected,
            "client_relay_interpretation: refused citation"
        );
    }
    assert_eq!(
        observed.count(),
        batches,
        "client_relay_interpretation: no commit attempted"
    );
    assert_eq!(
        replay(&p, "client_relay_interpretation: refused")
            .await
            .events,
        ledger.events
    );

    // A citing claim judged on a snapshot taken before another member's
    // relay write commits: the citing claim declares the relay stream at the
    // judged version (entry 5), so it conflicts with nothing written; the
    // same command, judged again, commits.
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    let third = commands
        .opinion(
            owner,
            0x6A434,
            Opinion {
                quote: OPINION_THREE.into(),
                speaker: SPEAKER_TWO.into(),
                channel: ClientChannel::Call,
            },
        )
        .await
        .expect("client_relay_interpretation: competing opinion");
    assert_eq!(numbers(&third), (3, None));
    let third_batch = observed.last();
    assert_eq!(declarations(&third_batch), [(TOPIC, 3), (relay, 3)]);
    assert_eq!(
        third_batch.idempotency.request_digest,
        opinion_digest(OPINION_THREE, SPEAKER_TWO, 1)
    );
    assert_relay_header(&third_batch, owner, 0x6A434);
    let third_recorded = recorded_statement(&third_batch.events[0]).clone();
    assert_eq!(
        (
            third_recorded.statement,
            &third_recorded.kind,
            third_recorded.recorder
        ),
        (3, &ClientStatementKind::Opinion, owner)
    );
    assert_eq!(
        commands
            .workbench(
                Some(pinned),
                member,
                0x6A445,
                record_claim(CLAIM_Q, cite(&[(1, 1)])),
            )
            .await
            .map(|result| result.target_id),
        Err(WorkbenchError::Conflict)
    );
    let stale_batch = observed.last();
    let stale_claim = stale_batch.events[0].header.stream_id;
    assert_eq!(
        declared(&stale_batch),
        BTreeMap::from([(TOPIC, 3), (stale_claim, 0), (relay, 3)])
    );
    let cited_q = commands
        .workbench(
            None,
            member,
            0x6A445,
            record_claim(CLAIM_Q, cite(&[(1, 1)])),
        )
        .await
        .expect("client_relay_interpretation: the citing claim judged again");
    let claim_q = cited_q.target_id;
    let q_batch = observed.last();
    assert_eq!(
        declared(&q_batch),
        BTreeMap::from([(TOPIC, 3), (claim_q, 0), (relay, 4)])
    );
    assert_claim_header(&q_batch, member, 0x6A445, claim_q);
    assert_eq!(
        claim_recorded(&q_batch.events[0]).interprets,
        Some(vec![ClientStatementCitation {
            statement_id: first.statement_id,
            version: 1,
        }])
    );

    // Every member reads the same S-11: opinions newest first, each
    // statement with the claims currently citing it in claim record order
    // (current state label, version and author handle); and the same S-02
    // candidates and citation numbers.
    let interpretation = |claim_id: Uuid, version: u64, text: &str, state: &str, author: &str| {
        ClientInterpretationWire {
            claim_id,
            version,
            text: text.into(),
            state: state.into(),
            author: author.into(),
            cited_version: None,
        }
    };
    let p_reviewed = interpretation(claim_p, 2, CLAIM_P, "Conditional assumption", OWNER_HANDLE);
    let q_recorded = interpretation(claim_q, 1, CLAIM_Q, "Uncertainty", MEMBER_HANDLE);
    let opinion_wire = |statement: u64,
                        quote: &str,
                        speaker: &str,
                        channel: ClientChannelWire,
                        recorder: &str,
                        interpretations: Vec<ClientInterpretationWire>| {
        ClientOpinionWire {
            statement,
            quote: quote.into(),
            speaker: speaker.into(),
            channel,
            source_time_micros: SAID_ON,
            recorder: recorder.into(),
            topic_version: 3,
            recorded_at_micros: NOW_MICROS,
            context_change: None,
            interpretations,
            corrections: vec![],
            superseded_by: None,
            supersedes: None,
        }
    };
    let read = commands.relay_alike().await;
    assert_eq!(
        read.opinions,
        [
            opinion_wire(
                3,
                OPINION_THREE,
                SPEAKER_TWO,
                ClientChannelWire::Call,
                OWNER_HANDLE,
                vec![],
            ),
            opinion_wire(
                1,
                OPINION_ONE,
                SPEAKER_ONE,
                ClientChannelWire::Meeting,
                MEMBER_HANDLE,
                vec![p_reviewed.clone(), q_recorded.clone()],
            ),
        ]
    );
    let [question] = read.questions.as_slice() else {
        panic!("client_relay_interpretation: one question");
    };
    assert_eq!(
        question
            .answers
            .iter()
            .map(|answer| (answer.statement, answer.interpretations.clone()))
            .collect::<Vec<_>>(),
        [(2, vec![p_reviewed.clone()])]
    );
    let candidate = |statement: u64,
                     kind: ClientStatementKindWire,
                     question: Option<u64>,
                     recorder: &str| ClientStatementCandidateWire {
        statement,
        version: 1,
        kind,
        question,
        recorder: recorder.into(),
        source_time_micros: SAID_ON,
        superseded_by: None,
    };
    let candidates = vec![
        candidate(1, ClientStatementKindWire::Opinion, None, MEMBER_HANDLE),
        candidate(2, ClientStatementKindWire::Answer, Some(1), OWNER_HANDLE),
        candidate(3, ClientStatementKindWire::Opinion, None, OWNER_HANDLE),
    ];
    assert_eq!(
        commands.workbench_alike().await,
        (
            candidates.clone(),
            BTreeMap::from([
                (claim_p, cite(&[(1, 1), (2, 1)])),
                (claim_q, cite(&[(1, 1)])),
            ])
        )
    );

    // A review with an empty list clears P's citations (present-empty in
    // the payload); only the interpretation lines change.
    commands
        .workbench(
            None,
            owner,
            0x6A442,
            review(claim_p, 2, "Conditional assumption", Some(vec![])),
        )
        .await
        .expect("client_relay_interpretation: review clears citations");
    let cleared = observed.last();
    assert_eq!(
        declared(&cleared),
        BTreeMap::from([(TOPIC, 3), (claim_p, 2), (decision, 0)])
    );
    assert_claim_header(&cleared, owner, 0x6A442, claim_p);
    assert_eq!(claim_reviewed(&cleared.events[0]).interprets, Some(vec![]));
    assert!(contains(
        cleared.events[0].header.payload.as_bytes(),
        b"interprets"
    ));
    let read = commands.relay_alike().await;
    assert_eq!(
        read.opinions
            .iter()
            .map(|opinion| (opinion.statement, opinion.interpretations.clone()))
            .collect::<Vec<_>>(),
        [(3, vec![]), (1, vec![q_recorded.clone()])]
    );
    assert_eq!(
        read.questions[0]
            .answers
            .iter()
            .map(|answer| (answer.statement, answer.interpretations.clone()))
            .collect::<Vec<_>>(),
        [(2, vec![])]
    );
    assert_eq!(
        commands.workbench_alike().await,
        (
            candidates,
            BTreeMap::from([(claim_p, vec![]), (claim_q, cite(&[(1, 1)]))])
        )
    );

    // The citing record replays its receipt; the same command id with other
    // citations conflicts; neither attempts a commit.
    let batches = observed.count();
    assert_eq!(
        commands
            .workbench(
                None,
                owner,
                0x6A440,
                record_claim(CLAIM_P, cite(&[(2, 1), (1, 1)])),
            )
            .await
            .map(|result| result.target_id),
        Ok(claim_p)
    );
    assert_eq!(
        commands
            .workbench(None, owner, 0x6A440, record_claim(CLAIM_P, cite(&[(1, 1)])))
            .await
            .map(|result| result.target_id),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        observed.count(),
        batches,
        "client_relay_interpretation: replayed"
    );

    // No claim command touched a statement event or the topic stream: the
    // relay stream is the earlier statements plus the competing opinion and
    // the topic stream is the seed's.
    assert_eq!(
        p.reader.load_events(relay).await.unwrap(),
        [relay_before.clone(), third_batch.events.clone()].concat()
    );
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    assert_eq!(p.reader.load_events(claim_p).await.unwrap().len(), 3);
    assert_eq!(p.reader.load_events(claim_q).await.unwrap().len(), 1);
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, 3);
    assert_eq!(
        fold_client_relay(&snapshot)
            .unwrap()
            .statements
            .iter()
            .map(|record| record.recorded.clone())
            .collect::<Vec<_>>(),
        [first.clone(), answer.clone(), third_recorded]
    );
    replay(&p, "client_relay_interpretation: gap free")
        .await
        .validate_gap_free()
        .unwrap();

    // Every fault rolls back the whole opinion and the whole citing claim,
    // content and receipt included; the recovered commands replay their
    // receipts.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x6A600, 0x6A600);
        let live = ObservedCommit::new(p.commit.clone(), false);
        let committing = Commands {
            p: &p,
            commit: &live,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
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
                .opinion(member, 0x6A470, first_opinion())
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let opinion = capture.last();
        assert_eq!((opinion.events.len(), opinion.content_writes.len()), (1, 2));
        assert_eq!(declarations(&opinion), [(TOPIC, 3), (relay, 0)]);
        rolled_back(h, &p, &opinion, stage).await;
        let batches = live.count();
        assert_eq!(
            committing
                .opinion(member, 0x6A470, first_opinion())
                .await
                .map(|receipt| numbers(&receipt)),
            Ok((1, None))
        );
        assert_eq!(
            capturing
                .workbench(None, owner, 0x6A471, record_claim(CLAIM_P, cite(&[(1, 1)])))
                .await
                .map(|result| result.target_id),
            Err(WorkbenchError::Unavailable)
        );
        let claim = capture.last();
        assert_eq!(claim.events.len(), 1);
        let claim_id = claim.events[0].header.stream_id;
        assert_eq!(
            declared(&claim),
            BTreeMap::from([(TOPIC, 3), (claim_id, 0), (relay, 1)])
        );
        rolled_back(h, &p, &claim, stage).await;
        assert_eq!(
            committing
                .workbench(None, owner, 0x6A471, record_claim(CLAIM_P, cite(&[(1, 1)])))
                .await
                .map(|result| result.target_id),
            Ok(claim_id)
        );
        assert_eq!(
            live.count(),
            batches,
            "client_relay_interpretation: replayed"
        );
        for (stream, stored) in [(relay, 1), (TOPIC, 3), (claim_id, 1)] {
            assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
        }
        replay(&p, "client_relay_interpretation: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "client_relay_interpretation: opinion_recorded attributed replay digest_conflict not_member shared_numbers citing_claim no_relay_declaration review_keeps refused unrelated_relay_write reads_alike review_clears claim_replay claim_conflict statements_unchanged rollback\n",
    );
}
