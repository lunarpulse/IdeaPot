// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 6 client statement correction and supersession persistence scenario.

use super::client_relay_support::lp;
use super::officialization::officialization_events;
use super::*;

/// Epic 6 entry 5: the member who recorded a client statement corrects a
/// transcription error as the statement's next wording version (only the
/// recorder may), and any member records what the client said later as a
/// new statement that supersedes an earlier one. A statement related to the
/// context (a current interpretation cites it, or the topic already
/// advanced for it) advances the topic in the same batch with the
/// correction or the later statement as the cause, opens reconsideration of
/// official version 1 and halts its irreversible execution; the batch
/// declares the citing claims' streams. An unrelated correction declares and
/// writes only the topic and relay streams. A citing claim declares the relay
/// stream. Replays, a mismatched retry, a stale wording version, a second
/// supersession, a claim reviewed or a relay write committed after the
/// judged snapshot, every commit fault and the S-11, S-02 and official reads
/// behave the same on every backend.
pub(super) async fn client_relay_correction(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::execution::{
        register_execution, ExecutionReceipt, RegisterExecutionRequest,
    };
    use crate::services::official::OfficialContentService;
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{
        client_relay_stream_id, correct_client_statement, fold_client_relay, pose_client_question,
        record_client_answer, revision_cause, supersede_client_statement, ClientChannel,
        ClientCorrectionReceipt, ClientQuestionPosed, ClientRelayError, ClientRelayEvent,
        ClientRelayReceipt, ClientRelayService, ClientStatementCitation, ClientStatementCorrected,
        ClientStatementKind, ClientStatementRecorded, ClientSupersessionReceipt, ClientWording,
        CorrectClientStatementRequest, DecisionOfficialized, ExecutionEvent,
        ExecutionJudgmentRequested, JudgmentRequestEffect, OfficialAgreement,
        PoseClientQuestionRequest, ReconsiderationEvent, ReconsiderationOpened,
        RecordClientAnswerRequest, Reversibility, SupersedeClientStatementRequest,
        TopicCommandPorts, TopicWorkbenchService,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{
        ClaimReviewNeedWire, ClientRelayWire, ClientStatementCandidateWire,
        ClientStatementCitationWire, ClientStatementKindWire, ClientSupersedesWire,
        TopicWorkbenchWire, WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x6A500);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x6A510);
    const OUTSIDER: Uuid = Uuid::from_u128(0x6A5FF);
    const OWNER_HANDLE: &str = "correction_owner";
    const MEMBER_HANDLE: &str = "correction_member";
    const WORDING: &str = "Adopt a written-decision pilot";
    const QUESTION: &str = "Which teams keep meeting notes today?";
    const QUOTE_ONE: &str = "Only the March pilot team keeps notes.";
    const QUOTE_ONE_FIXED: &str = "Only the March pilot team keeps written notes.";
    const QUOTE_ONE_AGAIN: &str = "Only the March pilot team keeps written notes daily.";
    const SPEAKER_ONE: &str = "Ms. Han, client PM";
    const SPEAKER_ONE_FIXED: &str = "Ms. Hahn, client PM";
    const QUOTE_TWO: &str = "We will confirm with the other teams.";
    const QUOTE_TWO_FIXED: &str = "We will confirm with the two other teams.";
    const SPEAKER_TWO: &str = "Mr. Lee, client lead";
    const QUOTE_LATER: &str = "Every team keeps notes after all.";
    const REASON: &str = "Typed from the call notes; the recording says written notes.";
    const REASON_TWO: &str = "Misheard the number of teams.";
    const REASON_AGAIN: &str = "The recording adds daily.";
    const CLAIM_P: &str = "The client keeps notes only in the pilot team";
    const CLAIM_Q: &str = "The client is moving every team to notes";
    /// 2025-11-03 00:00 UTC, before the fixed clock.
    const SAID_ON: i64 = 1_762_128_000_000_000;
    const NOW_MILLIS: i64 = 1_762_300_000_000;
    const NOW_MICROS: i64 = NOW_MILLIS * 1_000;

    type Corrected = (u64, u64, Option<u64>);
    type Superseded = (u64, u64, Option<u64>);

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
            content_id: Uuid::from_u128(0x6A520 + counter),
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
    fn corrected_event(recorded: &RecordedDomainEvent) -> &ClientStatementCorrected {
        match &recorded.event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementCorrected(event)) => event,
            other => panic!("client_relay_correction: not a correction: {other:?}"),
        }
    }
    fn recorded_statement(recorded: &RecordedDomainEvent) -> &ClientStatementRecorded {
        match &recorded.event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event)) => event,
            other => panic!("client_relay_correction: not a client statement: {other:?}"),
        }
    }
    fn corrected(receipt: &ClientCorrectionReceipt) -> Corrected {
        (
            receipt.statement,
            receipt.version,
            receipt.context_topic_version,
        )
    }
    fn superseded(receipt: &ClientSupersessionReceipt) -> Superseded {
        (
            receipt.statement,
            receipt.supersedes,
            receipt.context_topic_version,
        )
    }
    fn relay_numbers(receipt: &ClientRelayReceipt) -> (u64, Option<u64>) {
        (receipt.question, receipt.statement)
    }
    fn invalid<T>(error: ClientRelayError) -> Result<T, WorkbenchError> {
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&error),
        ))
    }
    /// Every event of one command: the stream it lands on, its causation
    /// (the command key, else the relay event it reacts to) and the AD-7
    /// envelope; and the one narrow guard: the citation watch of a single
    /// statement, no topic-wide, approval or deletion effect.
    fn assert_headers(
        candidate: &CommitBatch,
        who: Uuid,
        command: u128,
        placement: &[(Uuid, Uuid)],
    ) {
        let fence = candidate
            .topic_guard
            .as_ref()
            .expect("client_relay_correction: a correction fences new citations");
        assert_eq!(fence.topic_id, TOPIC);
        assert!(matches!(
            fence.scope,
            crate::TopicSnapshotGuardScope::ApprovalOnly
        ));
        assert_eq!(fence.citation_position, Some(fence.snapshot_position));
        assert_eq!(fence.cited_statements.len(), 1);
        assert!(fence.approval_position.is_none() && fence.approval_key.is_none());
        assert!(fence.deletion_position.is_none() && fence.deletion_roots.is_empty());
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
    /// `client-correction-v1`: topic, statement, version seen, words,
    /// speaker, channel code, said date, reason.
    fn correction_digest(correction: &Correction<'_>) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"client-correction-v1");
        hasher.update(TOPIC.as_bytes());
        hasher.update(correction.statement.to_be_bytes());
        hasher.update(correction.version.to_be_bytes());
        lp(&mut hasher, correction.quote);
        lp(&mut hasher, correction.speaker);
        hasher.update([channel_code(correction.channel)]);
        hasher.update(SAID_ON.to_be_bytes());
        lp(&mut hasher, correction.reason);
        hasher.finalize().into()
    }
    /// `client-supersede-v1`: topic, superseded number, words, speaker,
    /// channel code, said date, then the mark count (0 here).
    fn supersede_digest(supersedes: u64, quote: &str, speaker: &str) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"client-supersede-v1");
        hasher.update(TOPIC.as_bytes());
        hasher.update(supersedes.to_be_bytes());
        lp(&mut hasher, quote);
        lp(&mut hasher, speaker);
        hasher.update([channel_code(ClientChannel::Meeting)]);
        hasher.update(SAID_ON.to_be_bytes());
        hasher.update(0u64.to_be_bytes());
        hasher.finalize().into()
    }
    fn channel_code(channel: ClientChannel) -> u8 {
        match channel {
            ClientChannel::Meeting => 0,
            ClientChannel::Call => 1,
            ClientChannel::Email => 2,
            ClientChannel::Message => 3,
            ClientChannel::Other => 4,
        }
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
    /// One correction as the request carries it.
    #[derive(Clone, Copy)]
    struct Correction<'a> {
        statement: u64,
        version: u64,
        quote: &'a str,
        speaker: &'a str,
        channel: ClientChannel,
        reason: &'a str,
    }
    fn first_correction() -> Correction<'static> {
        Correction {
            statement: 1,
            version: 1,
            quote: QUOTE_ONE_FIXED,
            speaker: SPEAKER_ONE_FIXED,
            channel: ClientChannel::Call,
            reason: REASON,
        }
    }
    /// The real relay, execution and workbench commands and the S-11, S-02
    /// and official reads, all over the named workbench.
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
            command: u128,
            quote: &str,
            speaker: &str,
        ) -> Result<ClientRelayReceipt, WorkbenchError> {
            let reads = self.named(None);
            record_client_answer(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.member),
                RecordClientAnswerRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    question: 1,
                    quote: quote.into(),
                    speaker: speaker.into(),
                    channel: ClientChannel::Email,
                    source_time_micros: SAID_ON,
                    changes: vec![],
                },
            )
            .await
        }
        async fn correct(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            who: Uuid,
            command: u128,
            correction: Correction<'_>,
        ) -> Result<ClientCorrectionReceipt, WorkbenchError> {
            let reads = self.named(pinned);
            correct_client_statement(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                CorrectClientStatementRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    statement: correction.statement,
                    version: correction.version,
                    quote: correction.quote.into(),
                    speaker: correction.speaker.into(),
                    channel: correction.channel,
                    source_time_micros: SAID_ON,
                    reason: correction.reason.into(),
                },
            )
            .await
        }
        async fn supersede(
            &self,
            who: Uuid,
            command: u128,
            supersedes: u64,
        ) -> Result<ClientSupersessionReceipt, WorkbenchError> {
            let reads = self.named(None);
            supersede_client_statement(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                SupersedeClientStatementRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    supersedes,
                    quote: QUOTE_LATER.into(),
                    speaker: SPEAKER_TWO.into(),
                    channel: ClientChannel::Meeting,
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
                "client_relay_correction: every member reads S-11 alike"
            );
            reads.remove(0).0
        }
        /// The S-02 read of `viewer`.
        async fn s02(&self, viewer: Uuid) -> TopicWorkbenchWire {
            TopicWorkbenchService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
            .read_reflected(viewer, TOPIC)
            .await
            .unwrap()
            .0
        }
        /// The causes of reconsideration 1 as every member reads them.
        async fn causes(&self) -> Vec<(u64, String, bool)> {
            let service = OfficialContentService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            );
            let mut reads = Vec::new();
            for viewer in [self.owner, self.member] {
                let (content, _) = service.official_content(viewer, TOPIC).await.unwrap();
                reads.push(
                    content.reconsiderations[0]
                        .causes
                        .iter()
                        .map(|cause| (cause.topic_version, cause.text.clone(), cause.opened))
                        .collect::<Vec<_>>(),
                );
            }
            assert_eq!(reads[0], reads[1]);
            reads.remove(0)
        }
    }
    /// Raw fixture at topic version 3 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates only itself,
    /// proposes wording v1, agrees, and officializes version 1.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x6A550,
            &[
                (TOPIC, 0, 3),
                (decision, 0, 1),
                (OWNER_AGREE, 0, 1),
                (official_stream_id(TOPIC), 0, 1),
            ],
        );
        seed.content_writes = [
            "Client correction pilot",
            "Decide the pilot",
            "Owns the pilot",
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
                DomainEvent::DecisionOfficialized(DecisionOfficialized {
                    schema_version: 1,
                    official_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    wording_version: 1,
                    topic_version: 3,
                    wording: reference(3),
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
            .expect("client_relay_correction: seed");
    }
    /// A raw review of `claim` at its stream `version` clearing its
    /// citations; it changes no topic, relay or decision stream.
    async fn clear_citations(p: &PersistencePorts, owner: Uuid, claim: Uuid, version: u64) {
        let mut raw = batch(owner, 0x6A560, &[(claim, version, 1)]);
        raw.content_writes = vec![ContentWrite {
            reference: reference(16),
            body: "Reviewed without the client's words".into(),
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
                result: reference(16),
                reviewer: owner,
                interprets: Some(vec![]),
            })],
        );
        p.commit
            .commit(raw)
            .await
            .expect("client_relay_correction: competing review");
    }
    /// A raw relay write: question 2 kept on the relay stream at `version`.
    async fn raw_question(p: &PersistencePorts, member: Uuid, version: u64) {
        let relay = client_relay_stream_id(TOPIC);
        let mut raw = batch(member, 0x6A561, &[(relay, version, 1)]);
        raw.content_writes = vec![ContentWrite {
            reference: reference(17),
            body: "Who signs off for the other teams?".into(),
        }];
        officialization_events(
            &mut raw,
            vec![DomainEvent::ClientRelay(
                ClientRelayEvent::ClientQuestionPosed(ClientQuestionPosed {
                    question: 2,
                    topic_id: TOPIC,
                    topic_version: 6,
                    author: member,
                    body: reference(17),
                }),
            )],
        );
        p.commit
            .commit(raw)
            .await
            .expect("client_relay_correction: competing relay write");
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
        let before = replay(p, "client_relay_correction: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "client_relay_correction fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "client_relay_correction: rollback").await.events,
            before.events,
            "client_relay_correction fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "client_relay_correction fault_{stage:?}: no partial stream"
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
            "client_relay_correction fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("client_relay_correction: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("client_relay_correction: retry"),
            receipt
        );
    }

    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let executions = crate::execution_stream_id(TOPIC);
    let relay = client_relay_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));

    // Official version 1 at topic version 3 with one irreversible execution;
    // the owner is the only related member. The member keeps question 1 and
    // records the client's answer, unmarked; the owner's claim P interprets
    // it, declaring the relay stream it judged.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let official_event_id = p.reader.load_events(official).await.unwrap()[0]
        .header
        .event_id;
    let ids = FakeId::new(0x6A600, 0x6A600);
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
        .register(&FakeId::new(0x6A580, 0x6A580), 0x6A530)
        .await
        .expect("client_relay_correction: register");
    let linked = p.reader.load_events(executions).await.unwrap();
    assert_eq!(linked.len(), 1);
    let DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(registered)) = &linked[0].event
    else {
        panic!("client_relay_correction: registration");
    };
    let execution_id = registered.execution_id;
    let posed = commands
        .pose(0x6A531)
        .await
        .expect("client_relay_correction: pose");
    assert_eq!(relay_numbers(&posed), (1, None));
    let posed_event = observed.last().events[0].clone();
    let answered = commands
        .answer(0x6A532, QUOTE_ONE, SPEAKER_ONE)
        .await
        .expect("client_relay_correction: answer");
    assert_eq!(relay_numbers(&answered), (1, Some(1)));
    let answered_event = observed.last().events[0].clone();
    let first = recorded_statement(&answered_event).clone();
    assert_eq!(first.supersedes, None);
    let cited_p = commands
        .workbench(None, owner, 0x6A533, record_claim(CLAIM_P, cite(&[(1, 1)])))
        .await
        .expect("client_relay_correction: citing claim");
    let claim_p = cited_p.target_id;
    assert_eq!(
        declared(&observed.last()),
        BTreeMap::from([(TOPIC, 3), (claim_p, 0), (relay, 2)]),
        "client_relay_correction: a citing claim declares the relay stream"
    );
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap().len(), 3);

    // The owner did not record the statement: refused before any replay or
    // commit, nothing written.
    let batches = observed.count();
    let ledger = replay(&p, "client_relay_correction: not recorder").await;
    assert_eq!(
        commands
            .correct(None, owner, 0x6A534, first_correction())
            .await
            .map(|receipt| corrected(&receipt)),
        invalid(ClientRelayError::NotRecorder)
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        replay(&p, "client_relay_correction: not recorder")
            .await
            .events,
        ledger.events
    );

    // The recorder corrects the cited answer: wording v2 on the relay stream,
    // the caused advance to topic version 4, the opening of reconsideration 1
    // and the halt of the irreversible execution, all in one batch declaring
    // the topic, relay, citing claim, official and execution streams.
    let first_fix = commands
        .correct(None, member, 0x6A535, first_correction())
        .await
        .expect("client_relay_correction: correction");
    assert_eq!(corrected(&first_fix), (1, 2, Some(4)));
    assert!(!first_fix.cursor.is_empty());
    let fix_batch = observed.last();
    assert_eq!(
        declarations(&fix_batch),
        [
            (TOPIC, 3),
            (relay, 2),
            (claim_p, 1),
            (official, 1),
            (executions, 1),
        ]
    );
    assert_eq!(
        fix_batch.idempotency.key,
        IdempotencyKey {
            principal_id: member,
            command_type: "CorrectClientStatement".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x6A535),
        }
    );
    assert_eq!(
        fix_batch.idempotency.request_digest,
        correction_digest(&first_correction())
    );
    let fix_event_id = fix_batch.events[0].header.event_id;
    assert_eq!(
        fix_batch
            .topic_guard
            .as_ref()
            .map(|fence| &fence.cited_statements),
        Some(&BTreeSet::from([first.statement_id])),
        "client_relay_correction: the correction fences exactly its statement"
    );
    assert_headers(
        &fix_batch,
        member,
        0x6A535,
        &[
            (relay, fixture_uuid(0x6A535)),
            (TOPIC, fix_event_id),
            (official, fix_event_id),
            (executions, fix_event_id),
        ],
    );
    let fix = corrected_event(&fix_batch.events[0]).clone();
    assert_eq!(
        fix,
        ClientStatementCorrected {
            statement: 1,
            statement_id: first.statement_id,
            topic_id: TOPIC,
            topic_version: 3,
            version: 2,
            quote: fix.quote.clone(),
            speaker: fix.speaker.clone(),
            channel: ClientChannel::Call,
            source_time_micros: SAID_ON,
            reason: fix.reason.clone(),
            corrected_by: member,
        }
    );
    assert_eq!(
        written(&fix_batch),
        [
            (fix.quote.clone(), QUOTE_ONE_FIXED.to_owned()),
            (fix.speaker.clone(), SPEAKER_ONE_FIXED.to_owned()),
            (fix.reason.clone(), REASON.to_owned()),
        ]
    );
    let cause = revision_cause(fix_event_id, first.statement_id);
    assert_eq!(
        fix_batch.events[1..]
            .iter()
            .map(|recorded| recorded.event.clone())
            .collect::<Vec<_>>(),
        vec![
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
                    agreed_topic_version: 3,
                    topic_version: 4,
                    causes: vec![cause.clone()],
                }
            )),
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id,
                    topic_id: TOPIC,
                    topic_version: 4,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect: JudgmentRequestEffect::Halted,
                }
            )),
        ]
    );
    // The relay stream holds the question, the answer and its correction;
    // the reaction round-trips on the topic, official and execution streams.
    assert_eq!(
        p.reader.load_events(relay).await.unwrap(),
        [
            posed_event.clone(),
            answered_event.clone(),
            fix_batch.events[0].clone()
        ]
    );
    for (stream, stored, index) in [(TOPIC, 4, 1), (official, 2, 2), (executions, 2, 3)] {
        let events = p.reader.load_events(stream).await.unwrap();
        assert_eq!(events.len(), stored);
        assert_eq!(
            events.last(),
            Some(&fix_batch.events[index]),
            "client_relay_correction: stored reaction round-trips"
        );
    }
    assert_eq!(p.reader.load_events(claim_p).await.unwrap().len(), 1);
    for (reference, body) in [
        (&fix.quote, QUOTE_ONE_FIXED),
        (&fix.speaker, SPEAKER_ONE_FIXED),
        (&fix.reason, REASON),
        (&first.quote, QUOTE_ONE),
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
    let state = fold_client_relay(&snapshot).unwrap();
    let record = state.statement(1).unwrap();
    assert_eq!(
        (record.version, &record.current, record.corrections.len()),
        (
            2,
            &ClientWording {
                quote: fix.quote.clone(),
                speaker: fix.speaker.clone(),
                channel: ClientChannel::Call,
                source_time_micros: SAID_ON,
            },
            1
        )
    );
    assert_eq!(record.recorded, first, "the recording stays as recorded");
    let correction_sentence = format!(
        "Client statement 1 corrected by {MEMBER_HANDLE} to wording v2 changed the existing context at Topic v4."
    );
    assert_eq!(
        commands.causes().await,
        [(4, correction_sentence.clone(), true)]
    );

    // The same command replays its receipt (its own new version is not a
    // stale view); the same id with another reason conflicts; a new command
    // at the old wording version conflicts; unknown or zero numbers read
    // alike; a non-member is not found. None attempts a commit.
    let batches = observed.count();
    let ledger = replay(&p, "client_relay_correction: replay").await;
    assert_eq!(
        commands
            .correct(None, member, 0x6A535, first_correction())
            .await
            .expect("client_relay_correction: replay"),
        first_fix
    );
    let refused: [(
        u128,
        Uuid,
        Correction<'static>,
        Result<Corrected, WorkbenchError>,
    ); 6] = [
        (
            0x6A535,
            member,
            Correction {
                reason: REASON_TWO,
                ..first_correction()
            },
            Err(WorkbenchError::Conflict),
        ),
        (
            0x6A536,
            member,
            first_correction(),
            Err(WorkbenchError::Conflict),
        ),
        (
            0x6A537,
            member,
            Correction {
                statement: 999,
                ..first_correction()
            },
            invalid(ClientRelayError::NoSuchStatement),
        ),
        (
            0x6A538,
            member,
            Correction {
                statement: 0,
                ..first_correction()
            },
            invalid(ClientRelayError::NoSuchStatement),
        ),
        (
            0x6A539,
            member,
            Correction {
                version: 0,
                ..first_correction()
            },
            invalid(ClientRelayError::NoSuchStatement),
        ),
        (
            0x6A53A,
            OUTSIDER,
            first_correction(),
            Err(WorkbenchError::NotFound),
        ),
    ];
    for (command, who, correction, expected) in refused {
        assert_eq!(
            commands
                .correct(None, who, command, correction)
                .await
                .map(|receipt| corrected(&receipt)),
            expected,
            "client_relay_correction: refused correction {command:#x}"
        );
    }
    assert_eq!(
        observed.count(),
        batches,
        "client_relay_correction: no commit attempted"
    );
    assert_eq!(
        replay(&p, "client_relay_correction: replay").await.events,
        ledger.events
    );

    // A second answer nobody cites or marked: its correction is entry 1's
    // two-stream batch with one event; the topic, official and execution
    // streams keep their versions.
    let second = commands
        .answer(0x6A540, QUOTE_TWO, SPEAKER_TWO)
        .await
        .expect("client_relay_correction: second answer");
    assert_eq!(relay_numbers(&second), (1, Some(2)));
    let unrelated = Correction {
        statement: 2,
        version: 1,
        quote: QUOTE_TWO_FIXED,
        speaker: SPEAKER_TWO,
        channel: ClientChannel::Email,
        reason: REASON_TWO,
    };
    let second_fix = commands
        .correct(None, member, 0x6A541, unrelated)
        .await
        .expect("client_relay_correction: unrelated correction");
    assert_eq!(corrected(&second_fix), (2, 2, None));
    let unrelated_batch = observed.last();
    assert_eq!(declarations(&unrelated_batch), [(TOPIC, 4), (relay, 4)]);
    assert_eq!(unrelated_batch.content_writes.len(), 3);
    assert_headers(
        &unrelated_batch,
        member,
        0x6A541,
        &[(relay, fixture_uuid(0x6A541))],
    );
    for (stream, stored) in [(relay, 5), (TOPIC, 4), (official, 2), (executions, 2)] {
        assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
    }

    // Both members read the same S-02: the candidates at their current
    // wording versions, and claim P interprets a statement corrected since
    // it was cited.
    let mut views = Vec::new();
    for viewer in [owner, member] {
        let view = commands.s02(viewer).await;
        let claim = view
            .claims
            .iter()
            .find(|claim| claim.claim_id == claim_p)
            .expect("client_relay_correction: claim P on S-02");
        assert_eq!(
            view.claim_review_need(claim),
            Some(ClaimReviewNeedWire::CitedClientStatementChanged)
        );
        views.push((view.client_statements.clone(), claim.interprets.clone()));
    }
    assert_eq!(views[0], views[1]);
    let candidate =
        |statement: u64, version: u64, superseded_by: Option<u64>| ClientStatementCandidateWire {
            statement,
            version,
            kind: ClientStatementKindWire::Answer,
            question: Some(1),
            recorder: MEMBER_HANDLE.into(),
            source_time_micros: SAID_ON,
            superseded_by,
        };
    assert_eq!(
        views[0],
        (
            vec![candidate(1, 2, None), candidate(2, 2, None)],
            cite(&[(1, 1)])
        )
    );

    // The owner records what the client said later instead of answer 1: a
    // new answer to question 1 superseding it. Answer 1 is cited by claim P
    // and advanced the topic, so the batch advances the topic with the new
    // statement as the cause; reconsideration 1 is already open, so the
    // cause joins it.
    let later = commands
        .supersede(owner, 0x6A542, 1)
        .await
        .expect("client_relay_correction: later statement");
    assert_eq!(superseded(&later), (3, 1, Some(5)));
    let later_batch = observed.last();
    assert_eq!(
        declarations(&later_batch),
        [(TOPIC, 4), (relay, 5), (claim_p, 1), (official, 2)]
    );
    assert_eq!(
        later_batch.idempotency.key,
        IdempotencyKey {
            principal_id: owner,
            command_type: "SupersedeClientStatement".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x6A542),
        }
    );
    assert_eq!(
        later_batch.idempotency.request_digest,
        supersede_digest(1, QUOTE_LATER, SPEAKER_TWO)
    );
    let later_event_id = later_batch.events[0].header.event_id;
    assert_eq!(
        later_batch
            .topic_guard
            .as_ref()
            .map(|fence| &fence.cited_statements),
        Some(&BTreeSet::from([first.statement_id])),
        "client_relay_correction: the later statement fences the superseded one"
    );
    assert_headers(
        &later_batch,
        owner,
        0x6A542,
        &[(relay, fixture_uuid(0x6A542)), (TOPIC, later_event_id)],
    );
    let third = recorded_statement(&later_batch.events[0]).clone();
    assert_eq!(
        third,
        ClientStatementRecorded {
            statement: 3,
            statement_id: third.statement_id,
            topic_id: TOPIC,
            topic_version: 4,
            kind: ClientStatementKind::Answer { question: 1 },
            quote: third.quote.clone(),
            speaker: third.speaker.clone(),
            channel: ClientChannel::Meeting,
            source_time_micros: SAID_ON,
            recorder: owner,
            changes: None,
            supersedes: Some(1),
        }
    );
    assert_eq!(
        written(&later_batch),
        [
            (third.quote.clone(), QUOTE_LATER.to_owned()),
            (third.speaker.clone(), SPEAKER_TWO.to_owned()),
        ]
    );
    assert_eq!(
        later_batch.events[1].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: None,
            material_version: None,
            cause: Some(revision_cause(later_event_id, third.statement_id)),
            advanced_by: owner,
        })
    );
    let supersede_sentence = format!(
        "Client statement 3 recorded by {OWNER_HANDLE}, which supersedes client statement 1, changed the existing context at Topic v5."
    );
    assert_eq!(
        commands.causes().await,
        [
            (4, correction_sentence.clone(), true),
            (5, supersede_sentence.clone(), false)
        ]
    );
    // A second later statement against answer 1 is refused after the
    // replay of the first one, which still returns its receipt.
    let batches = observed.count();
    assert_eq!(
        commands
            .supersede(owner, 0x6A542, 1)
            .await
            .expect("client_relay_correction: later replay"),
        later
    );
    assert_eq!(
        commands
            .supersede(member, 0x6A543, 1)
            .await
            .map(|receipt| superseded(&receipt)),
        invalid(ClientRelayError::AlreadySuperseded)
    );
    assert_eq!(
        commands
            .supersede(member, 0x6A544, 999)
            .await
            .map(|receipt| superseded(&receipt)),
        invalid(ClientRelayError::NoSuchStatement)
    );
    assert_eq!(observed.count(), batches);

    // A correction judged on a snapshot taken before claim P stopped citing
    // answer 1 conflicts on P's stream and writes nothing; judged again, the
    // answer is still related (the topic advanced for it), so the batch
    // advances the topic without declaring any claim stream.
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    let pinned_position = pinned.access.authorization_position;
    clear_citations(&p, owner, claim_p, 1).await;
    let before = replay(&p, "client_relay_correction: claim conflict").await;
    let again = Correction {
        version: 2,
        quote: QUOTE_ONE_AGAIN,
        reason: REASON_AGAIN,
        ..first_correction()
    };
    assert_eq!(
        commands
            .correct(Some(pinned), member, 0x6A545, again)
            .await
            .map(|receipt| corrected(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert_eq!(
        failed.topic_guard,
        Some(TopicSnapshotGuard::statement_citations(
            TOPIC,
            pinned_position,
            BTreeSet::from([first.statement_id])
        )),
        "client_relay_correction: a correction fences new citations of its statement"
    );
    assert_eq!(
        declarations(&failed),
        [(TOPIC, 5), (relay, 6), (claim_p, 1), (official, 2)]
    );
    assert_eq!(
        replay(&p, "client_relay_correction: claim conflict")
            .await
            .events,
        before.events
    );
    for write in &failed.content_writes {
        assert!(p.content.get(&write.reference).await.unwrap().is_none());
    }
    let advanced_again = commands
        .correct(None, member, 0x6A545, again)
        .await
        .expect("client_relay_correction: correction judged again");
    assert_eq!(corrected(&advanced_again), (1, 3, Some(6)));
    assert_eq!(
        declarations(&observed.last()),
        [(TOPIC, 5), (relay, 6), (official, 2)]
    );

    // A citing claim judged on a snapshot taken before another relay write
    // conflicts on the relay stream; judged again, it commits.
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    raw_question(&p, member, 7).await;
    assert_eq!(
        commands
            .workbench(
                Some(pinned),
                owner,
                0x6A546,
                record_claim(CLAIM_Q, cite(&[(3, 1)]))
            )
            .await
            .map(|result| result.target_id),
        Err(WorkbenchError::Conflict)
    );
    let stale_claim = observed.last();
    assert_eq!(
        declared(&stale_claim),
        BTreeMap::from([
            (TOPIC, 6),
            (stale_claim.events[0].header.stream_id, 0),
            (relay, 7)
        ])
    );
    let claim_q = commands
        .workbench(None, owner, 0x6A546, record_claim(CLAIM_Q, cite(&[(3, 1)])))
        .await
        .expect("client_relay_correction: citing claim judged again")
        .target_id;
    assert_eq!(
        declared(&observed.last()),
        BTreeMap::from([(TOPIC, 6), (claim_q, 0), (relay, 8)])
    );
    let reviewed = p.reader.load_events(claim_p).await.unwrap();
    assert!(matches!(
        &reviewed[1].event,
        DomainEvent::ClaimReviewed(review) if review.interprets == Some(vec![])
    ));
    let q_batch = observed.last();
    let DomainEvent::ClaimRecorded(recorded_q) = &q_batch.events[0].event else {
        panic!("client_relay_correction: claim Q");
    };
    assert_eq!(
        recorded_q.interprets,
        Some(vec![ClientStatementCitation {
            statement_id: third.statement_id,
            version: 1,
        }])
    );

    // Every member reads the same S-11: answer 1 at wording v3 with both
    // corrections and the earlier wordings, superseded by answer 3; answer 3
    // supersedes it and advanced the context; answer 2's correction did not.
    let read = commands.relay_alike().await;
    // Questions read newest first: the raw question 2, then question 1.
    assert_eq!(
        read.questions
            .iter()
            .map(|question| question.question)
            .collect::<Vec<_>>(),
        [2, 1]
    );
    let question = &read.questions[1];
    let [one, two, three] = question.answers.as_slice() else {
        panic!("client_relay_correction: three answers");
    };
    assert_eq!(
        (
            one.statement,
            one.version(),
            one.quote.as_str(),
            one.superseded_by,
            one.supersedes
        ),
        (1, 3, QUOTE_ONE_AGAIN, Some(3), None)
    );
    assert_eq!(
        one.corrections
            .iter()
            .map(|correction| (
                correction.version,
                correction.reason.as_str(),
                correction.corrected_by.as_str(),
                correction.context_topic_version,
                correction.previous.version,
                correction.previous.quote.as_str()
            ))
            .collect::<Vec<_>>(),
        [
            (2, REASON, MEMBER_HANDLE, Some(4), 1, QUOTE_ONE),
            (3, REASON_AGAIN, MEMBER_HANDLE, Some(6), 2, QUOTE_ONE_FIXED),
        ]
    );
    assert!(one.interpretations.is_empty(), "claim P cites nothing now");
    assert_eq!(
        (
            two.version(),
            two.corrections[0].context_topic_version,
            two.superseded_by
        ),
        (2, None, None)
    );
    assert_eq!(
        (three.statement, three.superseded_by, three.supersedes),
        (
            3,
            None,
            Some(ClientSupersedesWire {
                statement: 1,
                context_topic_version: Some(5),
            })
        )
    );
    assert_eq!(
        three
            .interpretations
            .iter()
            .map(|interpretation| (interpretation.claim_id, interpretation.cited_version))
            .collect::<Vec<_>>(),
        [(claim_q, None)]
    );
    replay(&p, "client_relay_correction: gap free")
        .await
        .validate_gap_free()
        .unwrap();

    // Every fault rolls back the whole related correction batch (five
    // declared streams, three bodies), content and receipt included; the
    // recovered command replays the receipt with its context topic version.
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
        committing
            .register(&FakeId::new(0x6A580, 0x6A580), 0x6A570)
            .await
            .expect("client_relay_correction: fault fixture");
        committing
            .pose(0x6A571)
            .await
            .expect("client_relay_correction: fault question");
        committing
            .answer(0x6A572, QUOTE_ONE, SPEAKER_ONE)
            .await
            .expect("client_relay_correction: fault answer");
        let claim = committing
            .workbench(None, owner, 0x6A573, record_claim(CLAIM_P, cite(&[(1, 1)])))
            .await
            .expect("client_relay_correction: fault claim")
            .target_id;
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
                .correct(None, member, 0x6A574, first_correction())
                .await
                .map(|receipt| corrected(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let candidate = capture.last();
        assert_eq!(
            (candidate.events.len(), candidate.content_writes.len()),
            (4, 3)
        );
        assert_eq!(
            declarations(&candidate),
            [
                (TOPIC, 3),
                (relay, 2),
                (claim, 1),
                (official, 1),
                (executions, 1),
            ]
        );
        rolled_back(h, &p, &candidate, stage).await;
        for (stream, stored) in [
            (relay, 3),
            (TOPIC, 4),
            (official, 2),
            (executions, 2),
            (claim, 1),
        ] {
            assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
        }
        let batches = live.count();
        assert_eq!(
            committing
                .correct(None, member, 0x6A574, first_correction())
                .await
                .map(|receipt| corrected(&receipt)),
            Ok((1, 2, Some(4)))
        );
        assert_eq!(live.count(), batches, "client_relay_correction: replayed");
        replay(&p, "client_relay_correction: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }

    // The first citation of an unmarked answer and its correction race, in
    // both orders. Citation first: the correction judged on the snapshot
    // taken before it conflicts on the citation fence (no stream version
    // moved) and writes nothing; judged again it sees the citing claim,
    // advances the topic and declares the claim's stream. Correction first:
    // the citation judged before it conflicts on the relay stream; judged
    // again it cites the corrected wording and commits.
    for (citation_first, base) in [(true, 0x6A5A0_u128), (false, 0x6A5B0)] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x6A600, 0x6A600);
        let live = ObservedCommit::new(p.commit.clone(), false);
        let race = Commands {
            p: &p,
            commit: &live,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        };
        race.register(&FakeId::new(0x6A580, 0x6A580), base)
            .await
            .expect("client_relay_correction: race fixture");
        race.pose(base + 1)
            .await
            .expect("client_relay_correction: race question");
        race.answer(base + 2, QUOTE_ONE, SPEAKER_ONE)
            .await
            .expect("client_relay_correction: race answer");
        let pinned = p
            .workbench
            .workbench_snapshot(TOPIC)
            .await
            .unwrap()
            .unwrap();
        let name = if citation_first {
            "citation_first"
        } else {
            "correction_first"
        };
        if citation_first {
            let claim = race
                .workbench(
                    None,
                    owner,
                    base + 3,
                    record_claim(CLAIM_P, cite(&[(1, 1)])),
                )
                .await
                .expect("client_relay_correction: race citation")
                .target_id;
            let before = replay(&p, "client_relay_correction: race").await;
            assert_eq!(
                race.correct(Some(pinned), member, base + 4, first_correction())
                    .await
                    .map(|receipt| corrected(&receipt)),
                Err(WorkbenchError::Conflict),
                "client_relay_correction {name}: stale correction conflicts"
            );
            assert_eq!(
                declarations(&live.last()),
                [(TOPIC, 3), (relay, 2)],
                "client_relay_correction {name}: only the fence can refuse it"
            );
            assert_eq!(
                replay(&p, "client_relay_correction: race").await.events,
                before.events,
                "client_relay_correction {name}: nothing written"
            );
            assert_eq!(
                race.correct(None, member, base + 4, first_correction())
                    .await
                    .map(|receipt| corrected(&receipt)),
                Ok((1, 2, Some(4))),
                "client_relay_correction {name}: judged again with the cited claim"
            );
            assert_eq!(
                declarations(&live.last())
                    .iter()
                    .filter(|(stream, _)| *stream == claim)
                    .count(),
                1,
                "client_relay_correction {name}: the cited claim is reviewed again"
            );
            assert_eq!(
                race.causes().await.len(),
                1,
                "client_relay_correction {name}: reconsideration opened"
            );
        } else {
            assert_eq!(
                race.correct(None, member, base + 4, first_correction())
                    .await
                    .map(|receipt| corrected(&receipt)),
                Ok((1, 2, None))
            );
            let before = replay(&p, "client_relay_correction: race").await;
            assert_eq!(
                race.workbench(
                    Some(pinned),
                    owner,
                    base + 3,
                    record_claim(CLAIM_P, cite(&[(1, 1)]))
                )
                .await
                .map(|result| result.target_id),
                Err(WorkbenchError::Conflict),
                "client_relay_correction {name}: stale citation conflicts"
            );
            assert_eq!(
                replay(&p, "client_relay_correction: race").await.events,
                before.events,
                "client_relay_correction {name}: nothing written"
            );
            race.workbench(
                None,
                owner,
                base + 3,
                record_claim(CLAIM_P, cite(&[(1, 2)])),
            )
            .await
            .expect("client_relay_correction: citation of the corrected wording");
        }
        replay(&p, "client_relay_correction: race")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "client_relay_correction: citing_claim_declares_relay not_recorder corrected_batch caused_advance reconsideration_opened execution_halted replay digest_conflict stale_version no_such_statement unrelated_unchanged s02_review_need superseded_batch cause_joins already_superseded claim_conflict relay_conflict s11_alike rollback citation_first correction_first\n",
    );
}
