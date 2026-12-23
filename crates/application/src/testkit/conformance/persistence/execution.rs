// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 5 execution record and execution freeze persistence scenarios.

use super::officialization::{
    officialization_events, officialization_fixture, OFFICIALIZATION_TOPIC,
};
use super::*;

/// Story 5.3 uses the same topic/official/execution stream declarations on every
/// backend, including rollback at every persistence boundary.
pub(super) async fn execution_records(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::services::execution::{
        record_execution_progress, register_execution, state_execution_judgment, ExecutionService,
        RecordExecutionProgressRequest, RegisterExecutionRequest, StateExecutionJudgmentRequest,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::TopicCommandPorts;
    use crate::{ExecutionEvent, ExecutionJudgment, Reversibility};

    // Synthetic handles make the command fixture independent of whether the
    // backend requires account rows. No production port is added for tests.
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
                Some(snapshot) => Some(snapshot.clone()),
                None => self.inner.workbench_snapshot(topic_id).await?,
            };
            Ok(snapshot.map(|mut snapshot| {
                snapshot
                    .handles
                    .insert(self.owner, "execution_owner".into());
                snapshot
                    .handles
                    .insert(self.member, "execution_member".into());
                snapshot
            }))
        }
    }
    struct ObservedCommit {
        inner: Arc<dyn CommitPort>,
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
            assert!(candidate.topic_guard.is_none());
            self.batches.lock().unwrap().push(candidate.clone());
            self.inner.commit(candidate).await
        }
    }
    let topic = OFFICIALIZATION_TOPIC;
    let stream = crate::execution_stream_id(topic);
    let human = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };
    let registration = |command| RegisterExecutionRequest {
        topic_id: topic,
        command_id: fixture_uuid(command),
        official_version: 1,
        name: "Pilot rollout".into(),
        description: "A bounded team pilot".into(),
        assignee: "execution_member".into(),
        reversibility: Reversibility::Unclassified,
    };
    let progress = |command, version| RecordExecutionProgressRequest {
        topic_id: topic,
        command_id: fixture_uuid(command),
        number: 1,
        version,
        note: "First team onboarded".into(),
        completes: false,
    };
    let judgment = |command, version| StateExecutionJudgmentRequest {
        topic_id: topic,
        command_id: fixture_uuid(command),
        number: 1,
        version,
        judgment: ExecutionJudgment::Stop,
        reason: "Contract unsigned".into(),
        conditions: None,
        review_condition: "When the contract is signed".into(),
    };
    let clock = Arc::new(FakeClock::new(53));
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let official_ids = FakeId::new(0x53000, 0x53000);
    crate::officialize_decision(
        &crate::TopicCommandPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            ids: &official_ids,
            clock: clock.as_ref(),
        },
        &human(owner),
        crate::OfficializeDecisionRequest {
            topic_id: topic,
            command_id: fixture_uuid(0x53001),
            topic_version: 4,
            wording_version: 1,
        },
    )
    .await
    .unwrap();
    let reads = Arc::new(NamedWorkbench {
        inner: p.workbench.clone(),
        pinned: None,
        owner,
        member,
    });
    let observed = ObservedCommit {
        inner: p.commit.clone(),
        batches: std::sync::Mutex::new(Vec::new()),
    };
    let ids = FakeId::new(0x53100, 0x53100);
    let ports = TopicCommandPorts {
        commit: &observed,
        reads: reads.as_ref(),
        ids: &ids,
        clock: clock.as_ref(),
    };
    let registered = register_execution(&ports, &human(member), registration(0x53002))
        .await
        .unwrap();
    assert_eq!(
        (registered.number, registered.version, registered.held),
        (1, 1, None)
    );
    let events = p.reader.load_events(stream).await.unwrap();
    assert_eq!(events.len(), 1);
    let DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(record)) = &events[0].event
    else {
        panic!("execution registration")
    };
    assert_eq!(record.number, 1);
    assert_eq!(record.topic_version, 4);
    assert_eq!(record.official_version, 1);
    assert_eq!(record.assignee, member);
    assert_eq!(record.reversibility, Reversibility::Unclassified);
    assert_eq!(
        record.official_event_id,
        p.reader
            .load_events(crate::official_stream_id(topic))
            .await
            .unwrap()[0]
            .header
            .event_id
    );
    assert_eq!(workbench_topic_of(&events[0].event), Some(topic));
    let snapshot = reads.workbench_snapshot(topic).await.unwrap().unwrap();
    assert!(snapshot.events.contains(&events[0]));
    {
        let batches = observed.batches.lock().unwrap();
        let declarations: BTreeMap<_, _> = batches[0]
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect();
        assert_eq!(
            declarations,
            [
                (topic, 4),
                (crate::official_stream_id(topic), 1),
                (stream, 0)
            ]
            .into()
        );
        assert_eq!(batches[0].content_writes.len(), 2);
    }
    assert_eq!(
        register_execution(&ports, &human(member), registration(0x53002))
            .await
            .unwrap(),
        registered,
    );
    assert_eq!(p.reader.load_events(stream).await.unwrap().len(), 1);
    let progressed = record_execution_progress(&ports, &human(member), progress(0x53003, 1))
        .await
        .unwrap();
    assert_eq!(progressed.version, 2);
    let stated = state_execution_judgment(&ports, &human(owner), judgment(0x53004, 2))
        .await
        .unwrap();
    assert_eq!((stated.version, stated.held), (3, None));
    let held = state_execution_judgment(&ports, &human(member), judgment(0x53005, 3))
        .await
        .unwrap();
    assert_eq!(
        (held.version, held.held),
        (5, Some(ExecutionJudgment::Stop))
    );
    let events = p.reader.load_events(stream).await.unwrap();
    assert_eq!(events.len(), 5);
    let DomainEvent::Execution(ExecutionEvent::ExecutionJudgmentHeld(record)) = &events[4].event
    else {
        panic!("held in same batch")
    };
    assert_eq!(record.round, 1);
    assert_eq!(record.statements.len(), 2);
    assert_eq!(
        record
            .statements
            .iter()
            .map(|s| s.judge)
            .collect::<BTreeSet<_>>(),
        [owner, member].into()
    );
    assert_eq!(
        record_execution_progress(&ports, &human(member), progress(0x53006, 5)).await,
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(
                &ideapot_domain::execution::ExecutionError::Stopped
            )
        )),
    );
    let service = ExecutionService::new(
        reads.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let (wire, position) = service.read_reflected(owner, topic).await.unwrap();
    assert_eq!(
        position,
        reads
            .workbench_snapshot(topic)
            .await
            .unwrap()
            .unwrap()
            .access
            .authorization_position
    );
    assert_eq!(wire.executions.len(), 1);
    assert_eq!(
        wire.executions[0].state,
        ideapot_wire::ExecutionStateWire::Stopped
    );
    assert!(wire.executions[0].treated_as_irreversible);
    assert_eq!(wire.executions[0].held.len(), 1);
    assert_eq!(wire.executions[0].held[0].statements.len(), 2);
    let (member_wire, _) = service.read_reflected(member, topic).await.unwrap();
    assert_eq!(wire, member_wire);

    // An old judged snapshot loses to any other write on the execution stream,
    // even when its topic and official stream declarations still match.
    let pinned = NamedWorkbench {
        inner: p.workbench.clone(),
        pinned: Some(reads.workbench_snapshot(topic).await.unwrap().unwrap()),
        owner,
        member,
    };
    register_execution(&ports, &human(member), registration(0x53007))
        .await
        .unwrap();
    let before = p.reader.load_events(stream).await.unwrap();
    assert_eq!(
        state_execution_judgment(
            &TopicCommandPorts {
                reads: &pinned,
                ..ports
            },
            &human(owner),
            judgment(0x53008, 5),
        )
        .await,
        Err(WorkbenchError::Conflict),
    );
    assert_eq!(p.reader.load_events(stream).await.unwrap(), before);

    // Each failure rolls back content, events and the idempotent receipt.
    for (index, stage) in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ]
    .into_iter()
    .enumerate()
    {
        let request = registration(0x53200 + index as u128);
        let before = p.reader.load_events(stream).await.unwrap();
        // PG snapshot reads catch projections up as a transaction of their
        // own. Arm faults only after that read, so the injected error exercises
        // this command's commit, not a read-side projection catch-up.
        let fault_reads = NamedWorkbench {
            inner: p.workbench.clone(),
            pinned: Some(reads.workbench_snapshot(topic).await.unwrap().unwrap()),
            owner,
            member,
        };
        let fault_ports = TopicCommandPorts {
            reads: &fault_reads,
            ..ports
        };
        h.fail_next_commit_at(stage).await;
        assert_eq!(
            register_execution(&fault_ports, &human(member), request.clone()).await,
            Err(WorkbenchError::Unavailable)
        );
        assert_eq!(p.reader.load_events(stream).await.unwrap(), before);
        let failed = observed.batches.lock().unwrap().last().unwrap().clone();
        for write in &failed.content_writes {
            assert!(p.content.get(&write.reference).await.unwrap().is_none());
        }
        let idempotency = &failed.idempotency;
        assert!(p
            .commit
            .lookup_idempotent(&idempotency.key, idempotency.request_digest)
            .await
            .unwrap()
            .is_none());
        assert!(register_execution(&ports, &human(member), request)
            .await
            .is_ok());
    }
    replay(&p, "execution_records")
        .await
        .validate_gap_free()
        .unwrap();
    transcript.push_str("execution_records: registered progress joint_stop refused attributed replay stream_conflict rollback\n");
}

/// Story 5.9: the cause that opens reconsideration 1 of official version 1
/// also requests, in the same batch on the execution stream it declares, a
/// judgment on every incomplete execution linked to version 1: the
/// irreversible and unclassified executions are halted and refuse progress,
/// the reversible one continues with a judgment needed, and the completed one
/// is untouched. Only both judges' Resume in the round after the request lets
/// progress be recorded again. The cause replays its receipt, loses to an
/// execution write committed after its snapshot, and every commit fault rolls
/// back the source, the opening and the requests together on every backend.
pub(super) async fn execution_freeze(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::execution::{
        record_execution_progress, register_execution, state_execution_judgment, ExecutionReceipt,
        ExecutionService, RecordExecutionProgressRequest, RegisterExecutionRequest,
        StateExecutionJudgmentRequest,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::TopicCommandPorts;
    use crate::{
        DecisionOfficialized, ExecutionEvent, ExecutionJudgment, ExecutionJudgmentRequested,
        JudgmentRequestEffect, OfficialAgreement, ReconsiderationEvent, Reversibility,
    };
    use ideapot_domain::execution::ExecutionError;
    use ideapot_wire::{
        ExecutionJudgmentWire, ExecutionStateWire, ExecutionsWire, JudgmentRequestEffectWire,
        WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x59000);
    const MATERIAL: Uuid = Uuid::from_u128(0x59001);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x59010);
    const MEMBER_AGREE: Uuid = Uuid::from_u128(0x59011);
    const OWNER_HANDLE: &str = "freeze_owner";
    const MEMBER_HANDLE: &str = "freeze_member";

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
            content_id: Uuid::from_u128(0x59020 + counter),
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
    fn statement(statement_id: Uuid, who: Uuid) -> DomainEvent {
        DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
            schema_version: 1,
            statement_id,
            decision_id: decision_stream_id(TOPIC),
            topic_id: TOPIC,
            member: who,
            wording_version: 1,
            topic_version: 4,
            position: crate::DecisionPosition::Agree,
            reason: reference(6),
            audience: crate::StatementAudience::Holder,
        })
    }
    /// Synthetic handles make the assignee fixture independent of whether the
    /// backend requires account rows; `pinned` hands a command the snapshot
    /// taken before a competing commit. No production port is added.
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
    /// The real cause and execution commands and the execution read.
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
        /// The owner revises the Topic members material from `version`.
        async fn revise(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            command: u128,
            version: u64,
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
                &human(self.owner),
                WorkbenchCommandWire {
                    command_id: fixture_uuid(command),
                    topic_id: TOPIC,
                    action: WorkbenchActionWire::ReviseMaterial {
                        material_id: MATERIAL,
                        version,
                        filename: "pilot-log.md".into(),
                        body: format!("Notes v{}", version + 1),
                        reason: format!("Corrected v{version}"),
                        attachment: None,
                        interpretation: None,
                        position: None,
                    },
                },
            )
            .await
        }
        /// The member registers an execution under official version 1.
        async fn register(
            &self,
            command: u128,
            reversibility: Reversibility,
            assignee: &str,
        ) -> Result<ExecutionReceipt, WorkbenchError> {
            let reads = self.named(None);
            register_execution(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.member),
                RegisterExecutionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    official_version: 1,
                    name: format!("Pilot step {command:x}"),
                    description: "A bounded team pilot".into(),
                    assignee: assignee.into(),
                    reversibility,
                },
            )
            .await
        }
        async fn progress(
            &self,
            command: u128,
            number: u64,
            version: u64,
            completes: bool,
        ) -> Result<ExecutionReceipt, WorkbenchError> {
            let reads = self.named(None);
            record_execution_progress(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.member),
                RecordExecutionProgressRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    number,
                    version,
                    note: "Another team onboarded".into(),
                    completes,
                },
            )
            .await
        }
        async fn resume(
            &self,
            who: Uuid,
            command: u128,
            number: u64,
            version: u64,
        ) -> Result<ExecutionReceipt, WorkbenchError> {
            let reads = self.named(None);
            state_execution_judgment(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                StateExecutionJudgmentRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    number,
                    version,
                    judgment: ExecutionJudgment::Resume,
                    reason: "The revised log leaves the step as it is".into(),
                    conditions: Some("Only the two pilot teams".into()),
                    review_condition: "When the reconsideration closes".into(),
                },
            )
            .await
        }
        async fn read(&self, viewer: Uuid) -> ExecutionsWire {
            ExecutionService::new(
                Arc::new(self.named(None)),
                self.p.access.clone(),
                self.p.content.clone(),
                self.clock.clone(),
            )
            .read_reflected(viewer, TOPIC)
            .await
            .expect("execution_freeze: read")
            .0
        }
    }
    /// Raw fixture at topic version 4 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates both, registers
    /// the Topic members material M and proposes wording v1; both agree and
    /// the member's officialization records official version 1.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x59050,
            &[
                (TOPIC, 0, 4),
                (MATERIAL, 0, 1),
                (decision, 0, 1),
                (OWNER_AGREE, 0, 1),
                (MEMBER_AGREE, 0, 1),
                (official_stream_id(TOPIC), 0, 1),
            ],
        );
        seed.content_writes = [
            "Execution freeze pilot",
            "Decide the pilot",
            "Owns the pilot",
            "Pilot log",
            "Day one notes",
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
        let mut agreements = [(owner, OWNER_AGREE), (member, MEMBER_AGREE)];
        agreements.sort();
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
                DomainEvent::MaterialRegistered(crate::MaterialRegistered {
                    schema_version: 1,
                    material_id: MATERIAL,
                    topic_id: TOPIC,
                    title: reference(3),
                    body: reference(4),
                    original_location: None,
                    source_revision: None,
                    authored_at_micros: None,
                    audience: crate::MaterialAudience::TopicMembers,
                    registered_by: owner,
                    attachment: None,
                    offline: None,
                    connector: None,
                }),
                DomainEvent::DecisionProposed(crate::DecisionProposed {
                    schema_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    topic_version: 4,
                    wording: reference(5),
                    conditions: None,
                    uncertainty: None,
                    proposed_by: owner,
                    premises: None,
                }),
                statement(OWNER_AGREE, owner),
                statement(MEMBER_AGREE, member),
                DomainEvent::DecisionOfficialized(DecisionOfficialized {
                    schema_version: 1,
                    official_version: 1,
                    decision_id: decision,
                    topic_id: TOPIC,
                    wording_version: 1,
                    topic_version: 4,
                    wording: reference(5),
                    conditions: None,
                    uncertainty: None,
                    agreements: agreements
                        .iter()
                        .map(|(who, statement_id)| OfficialAgreement {
                            member: *who,
                            statement_id: *statement_id,
                        })
                        .collect(),
                    officialized_by: member,
                }),
            ],
        );
        p.commit.commit(seed).await.expect("execution_freeze: seed");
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
        let before = replay(p, "execution_freeze: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "execution_freeze fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "execution_freeze: rollback").await.events,
            before.events,
            "execution_freeze fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "execution_freeze fault_{stage:?}: no source, opening or request"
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
            "execution_freeze fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("execution_freeze: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("execution_freeze: retry"),
            receipt
        );
    }

    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let executions = crate::execution_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(59));
    let material_cause = |event_id: Uuid| crate::ChangeCause {
        kind: crate::ChangeCauseKind::MaterialRevised,
        target: crate::ChangeTarget::Material { id: MATERIAL },
        event_id,
    };
    let halted = || -> Result<ExecutionReceipt, WorkbenchError> {
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&ExecutionError::Halted),
        ))
    };

    // Official version 1 at topic version 4 with four linked executions:
    // irreversible, unclassified, reversible and an irreversible one that is
    // complete.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x59100, 0x59100);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: &clock,
        owner,
        member,
    };
    for (number, (command, reversibility, assignee)) in (1u64..).zip([
        (0x59032, Reversibility::Irreversible, MEMBER_HANDLE),
        (0x59033, Reversibility::Unclassified, OWNER_HANDLE),
        (0x59034, Reversibility::Reversible, MEMBER_HANDLE),
        (0x59035, Reversibility::Irreversible, OWNER_HANDLE),
    ]) {
        let registered = commands
            .register(command, reversibility, assignee)
            .await
            .expect("execution_freeze: register");
        assert_eq!(
            (registered.number, registered.version, registered.held),
            (number, 1, None)
        );
    }
    for (command, version, completes) in [(0x59036, 1, false), (0x59037, 2, true)] {
        assert_eq!(
            commands
                .progress(command, 4, version, completes)
                .await
                .expect("execution_freeze: fourth execution")
                .version,
            version + 1
        );
    }
    let linked = p.reader.load_events(executions).await.unwrap();
    assert_eq!(linked.len(), 6);
    let registered: Vec<Uuid> = linked
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(event)) => {
                Some(event.execution_id)
            }
            _ => None,
        })
        .collect();
    assert_eq!(registered.len(), 4);

    // The owner revises M: the revision, the topic advance, the opening and
    // the requests for executions 1-3 (number order) commit together; the
    // batch declares the execution stream beside the official stream.
    let opened = commands
        .revise(None, 0x59031, 1)
        .await
        .expect("execution_freeze: revision");
    let cause = observed.last();
    assert!(cause.topic_guard.is_none());
    assert_eq!(
        declarations(&cause),
        [
            (TOPIC, 4),
            (MATERIAL, 1),
            (decision, 1),
            (official, 1),
            (executions, 6)
        ]
        .into()
    );
    assert_eq!(cause.events.len(), 6);
    let revision_id = cause.events[0].header.event_id;
    assert!(matches!(
        &cause.events[0].event,
        DomainEvent::MaterialRevised(event) if event.material_id == MATERIAL && event.version == 2
    ));
    assert!(matches!(
        &cause.events[1].event,
        DomainEvent::TopicContextAdvanced(event) if event.cause == Some(material_cause(revision_id))
    ));
    let opening = &cause.events[2];
    assert!(matches!(
        &opening.event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(event))
            if event.reconsideration == 1
                && event.official_version == 1
                && event.agreed_topic_version == 4
                && event.topic_version == 5
                && event.causes == vec![material_cause(revision_id)]
    ));
    assert_eq!(opening.header.stream_id, official);
    for (recorded, (execution_id, effect)) in cause.events[3..].iter().zip([
        (registered[0], JudgmentRequestEffect::Halted),
        (registered[1], JudgmentRequestEffect::Halted),
        (registered[2], JudgmentRequestEffect::JudgmentNeeded),
    ]) {
        assert_eq!(
            recorded.event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(
                ExecutionJudgmentRequested {
                    execution_id,
                    topic_id: TOPIC,
                    topic_version: 5,
                    round: 1,
                    reconsideration: 1,
                    official_version: 1,
                    effect,
                }
            ))
        );
        assert_eq!(recorded.header.stream_id, executions);
        assert_eq!(recorded.header.causation_id, revision_id);
        assert_eq!(recorded.header.correlation_id, fixture_uuid(0x59031));
        assert_eq!(recorded.header.actor, human(owner).actor);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
    }
    assert!(matches!(
        p.reader
            .load_events(official)
            .await
            .unwrap()
            .iter()
            .map(|recorded| &recorded.event)
            .collect::<Vec<_>>()
            .as_slice(),
        [
            DomainEvent::DecisionOfficialized(_),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(_))
        ]
    ));
    let stored = p.reader.load_events(executions).await.unwrap();
    assert_eq!(stored.len(), 9);
    assert_eq!(stored[..6], linked[..]);
    assert_eq!(
        stored[6..],
        cause.events[3..],
        "execution_freeze: stored requests round-trip"
    );
    let global = replay(&p, "execution_freeze: batch order").await;
    assert_eq!(
        global.events[global.events.len() - 6..]
            .iter()
            .map(|event| &event.recorded)
            .collect::<Vec<_>>(),
        cause.events.iter().collect::<Vec<_>>(),
        "execution_freeze: one batch in its own order"
    );
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, 5);
    assert_eq!(snapshot.events.last(), cause.events.last());

    // Every current member reads the halts and the judgment needed alike.
    let read = commands.read(owner).await;
    assert_eq!(commands.read(member).await, read);
    let request = |number: u64, effect| {
        Some((
            effect,
            1,
            1,
            5,
            true,
            stored[5 + usize::try_from(number).unwrap()]
                .header
                .recorded_at,
        ))
    };
    assert_eq!(
        read.executions
            .iter()
            .map(|execution| (
                execution.number,
                execution.state,
                execution.round,
                execution.completed,
                execution.judgment_request.map(|open| (
                    open.effect,
                    open.reconsideration,
                    open.official_version,
                    open.topic_version,
                    open.reconsideration_open,
                    open.requested_at_micros
                ))
            ))
            .collect::<Vec<_>>(),
        [
            (
                1,
                ExecutionStateWire::Halted,
                2,
                false,
                request(1, JudgmentRequestEffectWire::Halted)
            ),
            (
                2,
                ExecutionStateWire::Halted,
                2,
                false,
                request(2, JudgmentRequestEffectWire::Halted)
            ),
            (
                3,
                ExecutionStateWire::NotJudged,
                2,
                false,
                request(3, JudgmentRequestEffectWire::JudgmentNeeded)
            ),
            (4, ExecutionStateWire::NotJudged, 1, true, None),
        ]
    );
    assert_eq!(
        read.executions[0].allowed_judgments,
        [ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume]
    );

    // Halted executions refuse progress and completion without a write.
    let before = replay(&p, "execution_freeze: halted").await;
    for (command, number, completes) in
        [(0x59040, 1, false), (0x59041, 1, true), (0x59042, 2, false)]
    {
        assert_eq!(
            commands.progress(command, number, 2, completes).await,
            halted(),
            "execution_freeze: halted execution {number}"
        );
    }
    assert_eq!(
        replay(&p, "execution_freeze: halted").await.events,
        before.events
    );

    // The reversible execution continues.
    let continued = commands
        .progress(0x59043, 3, 2, false)
        .await
        .expect("execution_freeze: reversible progress");
    assert_eq!(
        (continued.number, continued.version, continued.held),
        (3, 3, None)
    );

    // The completed execution has no request and stays complete.
    assert!(!p
        .reader
        .load_events(executions)
        .await
        .unwrap()
        .iter()
        .any(|recorded| matches!(
            &recorded.event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(event))
                if event.execution_id == registered[3]
        )));
    assert_eq!(
        commands.progress(0x59044, 4, 3, false).await,
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&ExecutionError::Completed)
        ))
    );

    // The owner's Resume alone leaves execution 1 halted; the member's Resume
    // in the same round holds in its own batch and progress is recorded.
    let first = commands
        .resume(owner, 0x59045, 1, 2)
        .await
        .expect("execution_freeze: owner resumes");
    assert_eq!((first.version, first.held), (3, None));
    assert_eq!(commands.progress(0x59046, 1, 3, false).await, halted());
    let held = commands
        .resume(member, 0x59047, 1, 3)
        .await
        .expect("execution_freeze: member resumes");
    assert_eq!(
        (held.version, held.held),
        (5, Some(ExecutionJudgment::Resume))
    );
    let joint = observed.last();
    assert!(joint.topic_guard.is_none());
    assert_eq!(declarations(&joint), [(TOPIC, 5), (executions, 11)].into());
    assert_eq!(joint.events.len(), 2);
    assert!(matches!(
        &joint.events[1].event,
        DomainEvent::Execution(ExecutionEvent::ExecutionJudgmentHeld(event))
            if event.round == 2
                && event.judgment == ExecutionJudgment::Resume
                && event.statements.len() == 2
    ));
    let resumed = commands
        .progress(0x59048, 1, 5, false)
        .await
        .expect("execution_freeze: progress after the joint Resume");
    assert_eq!(resumed.version, 6);
    let read = commands.read(member).await;
    assert_eq!(read.executions[0].state, ExecutionStateWire::Resumed);
    assert_eq!(read.executions[0].judgment_request, None);
    assert_eq!(read.executions[1].state, ExecutionStateWire::Halted);

    // The cause's command replays its receipt without a commit.
    let batches = observed.count();
    let ledger = replay(&p, "execution_freeze: replay").await;
    assert_eq!(
        commands.revise(None, 0x59031, 1).await,
        Ok(opened),
        "execution_freeze: the same cause replays its receipt"
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        replay(&p, "execution_freeze: replay").await.events,
        ledger.events
    );
    ledger.validate_gap_free().unwrap();

    // A cause judged on a snapshot, then progress on the reversible execution
    // commits: the cause's execution stream declaration conflicts and nothing
    // is written; judged again it opens with the request.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x59200, 0x59200);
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
        .register(0x59050, Reversibility::Reversible, MEMBER_HANDLE)
        .await
        .expect("execution_freeze: race registration");
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    commands
        .progress(0x59051, 1, 1, false)
        .await
        .expect("execution_freeze: competing progress");
    let before = replay(&p, "execution_freeze: race").await;
    assert_eq!(
        commands.revise(Some(pinned), 0x59052, 1).await,
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert_eq!(declarations(&failed)[&executions], 1);
    assert_eq!(failed.events.len(), 4);
    assert!(matches!(
        &failed.events[3].event,
        DomainEvent::Execution(ExecutionEvent::JudgmentRequested(event))
            if event.effect == JudgmentRequestEffect::JudgmentNeeded && event.round == 1
    ));
    assert_eq!(
        replay(&p, "execution_freeze: race").await.events,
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
    commands
        .revise(None, 0x59052, 1)
        .await
        .expect("execution_freeze: cause judged again");
    let retried = observed.last();
    assert_eq!(declarations(&retried)[&executions], 2);
    assert_eq!(retried.events.len(), 4);
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);
    assert_eq!(p.reader.load_events(executions).await.unwrap().len(), 3);

    // Every fault rolls back the whole cause batch: source, opening and
    // request, content and receipt included.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x59300, 0x59300);
        let live = ObservedCommit::new(p.commit.clone(), false);
        Commands {
            p: &p,
            commit: &live,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        }
        .register(0x59060, Reversibility::Irreversible, MEMBER_HANDLE)
        .await
        .expect("execution_freeze: fault fixture");
        let capture = ObservedCommit::new(p.commit.clone(), true);
        assert_eq!(
            Commands {
                p: &p,
                commit: &capture,
                ids: &ids,
                clock: &clock,
                owner,
                member,
            }
            .revise(None, 0x59061, 1)
            .await,
            Err(WorkbenchError::Unavailable)
        );
        let cause = capture.last();
        assert_eq!(cause.events.len(), 4);
        assert!(matches!(
            &cause.events[3].event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(event))
                if event.effect == JudgmentRequestEffect::Halted
        ));
        rolled_back(h, &p, &cause, stage).await;
        assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);
        assert_eq!(p.reader.load_events(executions).await.unwrap().len(), 2);
        replay(&p, "execution_freeze: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "execution_freeze: opened_with_requests halted_refused reversible_continues completed_untouched resumed replay race_conflict rollback\n",
    );
}
