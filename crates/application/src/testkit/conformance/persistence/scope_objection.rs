// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 5 participation scope objection persistence scenario.

use super::officialization::officialization_events;
use super::*;

/// Story 5.10: participation objections live on the topic's own objection
/// stream, attributed to the topic, and never advance the topic. A
/// non-related member raises (its own Accept); the owner and the objector
/// rejecting it resolves it in the last judgment's batch with the scope
/// unchanged; a new objection accepted by every required party relates the
/// objector, advances the topic with the participation cause and, in that
/// one batch, opens reconsideration of official version 1 and halts its
/// irreversible execution. Replays, a mismatched retry, a relation committed
/// after the judged snapshot and every commit fault behave the same on every
/// backend.
pub(super) async fn participation_scope_objection(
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
    use crate::TopicCommandPorts;
    use crate::{
        fold_scope_objections, judge_scope_objection, raise_scope_objection,
        scope_objection_stream_id, DecisionOfficialized, ExecutionEvent,
        ExecutionJudgmentRequested, JudgeScopeObjectionRequest, JudgmentRequestEffect,
        OfficialAgreement, RaiseScopeObjectionRequest, ReconsiderationEvent, ReconsiderationOpened,
        Reversibility, ScopeJudgment, ScopeJudgmentRef, ScopeObjectionError, ScopeObjectionEvent,
        ScopeObjectionJudged, ScopeObjectionRaised, ScopeObjectionReceipt, ScopeObjectionResolved,
        ScopeOutcome,
    };
    use ideapot_domain::topic::scope_objection::{
        objection_status, required_parties, ObjectionStatus,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{
        ImpactCauseKindWire, ImpactReconsiderationWire, RelatedMemberWire, ScopeJudgmentWire,
        ScopeObjectionStatusWire, ScopeOutcomeWire,
    };

    const TOPIC: Uuid = Uuid::from_u128(0x5A000);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x5A010);
    const OWNER_HANDLE: &str = "scope_owner";
    const MEMBER_HANDLE: &str = "scope_member";
    const IMPACT: &str = "My team runs the pilot rollout";
    const REASON: &str = "I operate the rollout scripts";
    const SECOND_IMPACT: &str = "The rollout now reaches my team";
    const SECOND_REASON: &str = "I operate the rollout scripts again";
    const OWNER_REJECT: &str = "The pilot does not reach your team";
    const MEMBER_REJECT: &str = "I can follow the decision without joining";
    const OWNER_ACCEPT: &str = "The rollout now depends on your scripts";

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
            content_id: Uuid::from_u128(0x5A020 + counter),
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
    fn written(candidate: &CommitBatch, body: &str) -> ContentRef {
        let write = candidate
            .content_writes
            .iter()
            .find(|write| write.body == body)
            .expect("participation_scope_objection: trimmed body written");
        assert_eq!(write.reference.version, 1);
        write.reference.clone()
    }
    fn objection_event(recorded: &RecordedDomainEvent) -> &ScopeObjectionEvent {
        match &recorded.event {
            DomainEvent::ScopeObjection(event) => event,
            other => panic!("participation_scope_objection: not an objection event: {other:?}"),
        }
    }
    /// Every event of one command: the stream it lands on, its causation
    /// (the command key, else the fact it reacts to) and the AD-7 envelope.
    fn assert_headers(
        candidate: &CommitBatch,
        who: Uuid,
        command: u128,
        placement: &[(Uuid, Uuid)],
    ) {
        assert_eq!(candidate.events.len(), placement.len());
        for (recorded, (stream, causation)) in candidate.events.iter().zip(placement) {
            assert_eq!(recorded.header.stream_id, *stream);
            assert_eq!(recorded.header.causation_id, *causation);
            assert_eq!(recorded.header.correlation_id, fixture_uuid(command));
            assert_eq!(recorded.header.actor, human(who).actor);
            assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
            assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
        }
    }
    fn lp(hasher: &mut Sha256, text: &str) {
        hasher.update((text.len() as u64).to_be_bytes());
        hasher.update(text.as_bytes());
    }
    fn raise_digest(impact: &str, reason: &str) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"scope-objection-raise-v1");
        hasher.update(TOPIC.as_bytes());
        lp(&mut hasher, impact);
        lp(&mut hasher, reason);
        hasher.finalize().into()
    }
    fn judge_digest(
        objection: u64,
        version: u64,
        judgment: ScopeJudgment,
        reason: &str,
    ) -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"scope-objection-judgment-v1");
        hasher.update(TOPIC.as_bytes());
        hasher.update(objection.to_be_bytes());
        hasher.update(version.to_be_bytes());
        hasher.update([match judgment {
            ScopeJudgment::Accept => 0u8,
            ScopeJudgment::Reject => 1u8,
        }]);
        lp(&mut hasher, reason);
        hasher.finalize().into()
    }
    fn outcome_of(receipt: &ScopeObjectionReceipt) -> (u64, u64, Option<ScopeOutcome>) {
        (receipt.objection, receipt.version, receipt.outcome)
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
    /// The real objection and execution commands and the S-09 and official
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
        async fn raise(
            &self,
            command: u128,
            impact: &str,
            reason: &str,
        ) -> Result<ScopeObjectionReceipt, WorkbenchError> {
            let reads = self.named(None);
            raise_scope_objection(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(self.member),
                RaiseScopeObjectionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    impact: impact.into(),
                    reason: reason.into(),
                },
            )
            .await
        }
        async fn judge(
            &self,
            pinned: Option<WorkbenchSnapshot>,
            who: Uuid,
            command: u128,
            (objection, version): (u64, u64),
            judgment: ScopeJudgment,
            reason: &str,
        ) -> Result<ScopeObjectionReceipt, WorkbenchError> {
            let reads = self.named(pinned);
            judge_scope_objection(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(who),
                JudgeScopeObjectionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    objection,
                    version,
                    judgment,
                    reason: reason.into(),
                },
            )
            .await
        }
        /// The owner registers an irreversible execution under official v1.
        async fn register(&self, command: u128) -> Result<ExecutionReceipt, WorkbenchError> {
            let reads = self.named(None);
            register_execution(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: &reads,
                    ids: self.ids,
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
    /// Raw fixture at topic version 3 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates only itself,
    /// proposes wording v1, agrees, and officializes version 1.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x5A050,
            &[
                (TOPIC, 0, 3),
                (decision, 0, 1),
                (OWNER_AGREE, 0, 1),
                (official_stream_id(TOPIC), 0, 1),
            ],
        );
        seed.content_writes = [
            "Participation scope pilot",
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
            .expect("participation_scope_objection: seed");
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
        let before = replay(p, "participation_scope_objection: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "participation_scope_objection fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "participation_scope_objection: rollback")
                .await
                .events,
            before.events,
            "participation_scope_objection fault_{stage:?}: ledger rolls back"
        );
        for expected in &candidate.expected_versions {
            assert_eq!(
                p.reader
                    .load_events(expected.stream_id)
                    .await
                    .unwrap()
                    .len() as u64,
                expected.version,
                "participation_scope_objection fault_{stage:?}: no partial stream"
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
            "participation_scope_objection fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("participation_scope_objection: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("participation_scope_objection: retry"),
            receipt
        );
    }

    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let executions = crate::execution_stream_id(TOPIC);
    let objections = scope_objection_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(510));
    let mut parties = [owner, member];
    parties.sort();
    let invalid =
        |error: ScopeObjectionError| -> Result<(u64, u64, Option<ScopeOutcome>), WorkbenchError> {
            Err(WorkbenchError::Invalid(
                crate::services::refusal::Refuse::code(&error),
            ))
        };

    // Official version 1 at topic version 3 with one irreversible execution;
    // the owner is the only related member.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let official_event_id = p.reader.load_events(official).await.unwrap()[0]
        .header
        .event_id;
    let ids = FakeId::new(0x5A100, 0x5A100);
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
        .register(0x5A030)
        .await
        .expect("participation_scope_objection: register");
    let linked = p.reader.load_events(executions).await.unwrap();
    assert_eq!(linked.len(), 1);
    let DomainEvent::Execution(ExecutionEvent::ExecutionRegistered(registered)) = &linked[0].event
    else {
        panic!("participation_scope_objection: registration");
    };
    let execution_id = registered.execution_id;
    let topic_events = p.reader.load_events(TOPIC).await.unwrap();
    assert_eq!(topic_events.len(), 3);

    // The member raises objection 1: the raise and its own Accept on the
    // objection stream only, with both trimmed bodies; the topic stays at 3.
    let first = commands
        .raise(0x5A031, &format!("  {IMPACT}  "), &format!("\n{REASON} "))
        .await
        .expect("participation_scope_objection: raise");
    assert_eq!(outcome_of(&first), (1, 2, None));
    assert!(!first.cursor.is_empty());
    let raised_batch = observed.last();
    assert!(raised_batch.topic_guard.is_none());
    assert_eq!(
        declarations(&raised_batch),
        [(TOPIC, 3), (objections, 0)].into()
    );
    assert_eq!(raised_batch.content_writes.len(), 2);
    let impact_ref = written(&raised_batch, IMPACT);
    let reason_ref = written(&raised_batch, REASON);
    assert_eq!(
        raised_batch.idempotency.key,
        IdempotencyKey {
            principal_id: member,
            command_type: "RaiseScopeObjection".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x5A031),
        }
    );
    assert_eq!(
        raised_batch.idempotency.request_digest,
        raise_digest(IMPACT, REASON)
    );
    let ScopeObjectionEvent::ScopeObjectionRaised(first_raised) =
        objection_event(&raised_batch.events[0]).clone()
    else {
        panic!("participation_scope_objection: raise first");
    };
    assert!(!first_raised.objection_id.is_nil());
    assert!(raised_batch
        .events
        .iter()
        .all(|recorded| recorded.header.event_id != first_raised.objection_id));
    assert_eq!(
        first_raised,
        ScopeObjectionRaised {
            objection: 1,
            objection_id: first_raised.objection_id,
            topic_id: TOPIC,
            topic_version: 3,
            objector: member,
            impact: impact_ref.clone(),
            reason: reason_ref.clone(),
        }
    );
    assert_eq!(
        raised_batch.events[1].event,
        DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionJudged(
            ScopeObjectionJudged {
                objection: 1,
                topic_id: TOPIC,
                topic_version: 3,
                party: member,
                judgment: ScopeJudgment::Accept,
                reason: reason_ref.clone(),
            }
        ))
    );
    assert_headers(
        &raised_batch,
        member,
        0x5A031,
        &[
            (objections, fixture_uuid(0x5A031)),
            (objections, raised_batch.events[0].header.event_id),
        ],
    );
    assert_eq!(
        p.reader.load_events(objections).await.unwrap(),
        raised_batch.events
    );
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    for (reference, body) in [(&impact_ref, IMPACT), (&reason_ref, REASON)] {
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
    assert_eq!(snapshot.access.facts.version, 3);
    assert_eq!(
        snapshot.events[snapshot.events.len() - 2..],
        raised_batch.events[..]
    );
    let state = fold_scope_objections(&snapshot).unwrap();
    assert_eq!((state.version, state.objections.len()), (2, 1));
    assert_eq!(
        (
            state.objections[0].raised_event_id,
            &state.objections[0].raised,
            state.objections[0].version
        ),
        (raised_batch.events[0].header.event_id, &first_raised, 2)
    );
    let required = required_parties(owner, member, &snapshot.access.facts);
    assert_eq!(required.parties, parties.into());
    assert_eq!(
        objection_status(&state.objections[0], &required, &snapshot.access.facts),
        ObjectionStatus::Reviewing
    );

    // The owner rejects: one judgment, unresolved; the member rejects too:
    // the judgment and the rejection in one batch, the topic unchanged.
    let owner_reject = commands
        .judge(
            None,
            owner,
            0x5A032,
            (1, 2),
            ScopeJudgment::Reject,
            OWNER_REJECT,
        )
        .await
        .expect("participation_scope_objection: owner rejects");
    assert_eq!(outcome_of(&owner_reject), (1, 3, None));
    let owner_rejected = observed.last();
    assert!(owner_rejected.topic_guard.is_none());
    assert_eq!(
        declarations(&owner_rejected),
        [(TOPIC, 3), (objections, 2)].into()
    );
    assert_eq!(
        owner_rejected.idempotency.key,
        IdempotencyKey {
            principal_id: owner,
            command_type: "JudgeScopeObjection".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x5A032),
        }
    );
    assert_eq!(
        owner_rejected.idempotency.request_digest,
        judge_digest(1, 2, ScopeJudgment::Reject, OWNER_REJECT)
    );
    assert_eq!(
        owner_rejected.events[0].event,
        DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionJudged(
            ScopeObjectionJudged {
                objection: 1,
                topic_id: TOPIC,
                topic_version: 3,
                party: owner,
                judgment: ScopeJudgment::Reject,
                reason: written(&owner_rejected, OWNER_REJECT),
            }
        ))
    );
    assert_headers(
        &owner_rejected,
        owner,
        0x5A032,
        &[(objections, fixture_uuid(0x5A032))],
    );
    let member_reject = commands
        .judge(
            None,
            member,
            0x5A033,
            (1, 3),
            ScopeJudgment::Reject,
            MEMBER_REJECT,
        )
        .await
        .expect("participation_scope_objection: member rejects");
    assert_eq!(
        outcome_of(&member_reject),
        (1, 5, Some(ScopeOutcome::Rejected))
    );
    let rejected = observed.last();
    assert!(rejected.topic_guard.is_none());
    assert_eq!(
        declarations(&rejected),
        [(TOPIC, 3), (objections, 3)].into()
    );
    assert_eq!(rejected.content_writes.len(), 1);
    let member_judged_id = rejected.events[0].header.event_id;
    assert_headers(
        &rejected,
        member,
        0x5A033,
        &[
            (objections, fixture_uuid(0x5A033)),
            (objections, member_judged_id),
        ],
    );
    let judgment_ids = |owner_id: Uuid, member_id: Uuid| -> Vec<ScopeJudgmentRef> {
        parties
            .iter()
            .map(|party| ScopeJudgmentRef {
                party: *party,
                judgment_id: if *party == owner { owner_id } else { member_id },
            })
            .collect()
    };
    assert_eq!(
        rejected.events[1].event,
        DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionResolved(
            ScopeObjectionResolved {
                objection: 1,
                topic_id: TOPIC,
                topic_version: 3,
                outcome: ScopeOutcome::Rejected,
                judgments: judgment_ids(owner_rejected.events[0].header.event_id, member_judged_id),
            }
        ))
    );
    assert_eq!(p.reader.load_events(objections).await.unwrap().len(), 5);
    assert_eq!(p.reader.load_events(TOPIC).await.unwrap(), topic_events);
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 1);

    // A new objection gets the next number from the same stream.
    let again = commands
        .raise(0x5A034, SECOND_IMPACT, SECOND_REASON)
        .await
        .expect("participation_scope_objection: raise again");
    assert_eq!(outcome_of(&again), (2, 2, None));
    let reraised = observed.last();
    assert_eq!(
        declarations(&reraised),
        [(TOPIC, 3), (objections, 5)].into()
    );
    let second_reason = written(&reraised, SECOND_REASON);
    let ScopeObjectionEvent::ScopeObjectionRaised(second_raised) =
        objection_event(&reraised.events[0]).clone()
    else {
        panic!("participation_scope_objection: raise again first");
    };
    assert_eq!(
        (
            second_raised.objection,
            second_raised.topic_version,
            second_raised.objector,
            &second_raised.reason
        ),
        (2, 3, member, &second_reason)
    );
    assert_ne!(second_raised.objection_id, first_raised.objection_id);
    let member_accept_id = reraised.events[1].header.event_id;

    // The owner accepts: the judgment and the acceptance on the objection
    // stream, the new related member and the caused advance on the topic
    // stream, the opening on the official stream and the halt on the
    // execution stream, all in one batch reacting to the acceptance.
    let accepted = commands
        .judge(
            None,
            owner,
            0x5A035,
            (2, 2),
            ScopeJudgment::Accept,
            OWNER_ACCEPT,
        )
        .await
        .expect("participation_scope_objection: owner accepts");
    assert_eq!(outcome_of(&accepted), (2, 4, Some(ScopeOutcome::Accepted)));
    let acceptance = observed.last();
    assert!(acceptance.topic_guard.is_none());
    assert_eq!(
        declarations(&acceptance),
        [(TOPIC, 3), (objections, 7), (official, 1), (executions, 1)].into()
    );
    assert_eq!(acceptance.content_writes.len(), 1);
    let owner_accept_id = acceptance.events[0].header.event_id;
    let resolved_id = acceptance.events[1].header.event_id;
    assert_headers(
        &acceptance,
        owner,
        0x5A035,
        &[
            (objections, fixture_uuid(0x5A035)),
            (objections, owner_accept_id),
            (TOPIC, resolved_id),
            (TOPIC, resolved_id),
            (official, resolved_id),
            (executions, resolved_id),
        ],
    );
    let cause = crate::ChangeCause {
        kind: crate::ChangeCauseKind::ParticipationScopeAccepted,
        target: crate::ChangeTarget::ScopeObjection {
            id: second_raised.objection_id,
        },
        event_id: resolved_id,
    };
    assert_eq!(
        acceptance
            .events
            .iter()
            .map(|recorded| recorded.event.clone())
            .collect::<Vec<_>>(),
        vec![
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionJudged(
                ScopeObjectionJudged {
                    objection: 2,
                    topic_id: TOPIC,
                    topic_version: 3,
                    party: owner,
                    judgment: ScopeJudgment::Accept,
                    reason: written(&acceptance, OWNER_ACCEPT),
                }
            )),
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionResolved(
                ScopeObjectionResolved {
                    objection: 2,
                    topic_id: TOPIC,
                    topic_version: 3,
                    outcome: ScopeOutcome::Accepted,
                    judgments: judgment_ids(owner_accept_id, member_accept_id),
                }
            )),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: TOPIC,
                member_id: member,
                reason: second_reason.clone(),
            }),
            DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
                schema_version: 1,
                topic_id: TOPIC,
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: owner,
            }),
            DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
                ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: TOPIC,
                    decision_id: decision,
                    official_version: 1,
                    official_event_id,
                    agreed_topic_version: 3,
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
    for (stream, stored, from) in [
        (objections, 9, 7),
        (TOPIC, 5, 3),
        (official, 2, 1),
        (executions, 2, 1),
    ] {
        let events = p.reader.load_events(stream).await.unwrap();
        assert_eq!(events.len(), stored);
        assert_eq!(
            events[from..],
            acceptance
                .events
                .iter()
                .filter(|recorded| recorded.header.stream_id == stream)
                .cloned()
                .collect::<Vec<_>>()[..],
            "participation_scope_objection: stored reaction round-trips"
        );
    }
    let global = replay(&p, "participation_scope_objection: batch order").await;
    assert_eq!(
        global.events[global.events.len() - 6..]
            .iter()
            .map(|event| &event.recorded)
            .collect::<Vec<_>>(),
        acceptance.events.iter().collect::<Vec<_>>(),
        "participation_scope_objection: one batch in its own order"
    );
    global.validate_gap_free().unwrap();
    assert_eq!(
        p.content.get(&second_reason).await.unwrap().as_deref(),
        Some(SECOND_REASON),
        "participation_scope_objection: the related reason is the objection's reason"
    );
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, 5);
    assert_eq!(snapshot.access.facts.related, parties.into());
    let state = fold_scope_objections(&snapshot).unwrap();
    assert_eq!(
        (
            state.version,
            state
                .objections
                .iter()
                .map(|record| (record.raised.objection, record.version))
                .collect::<Vec<_>>()
        ),
        (9, vec![(1, 5), (2, 4)])
    );
    assert_eq!(
        state.objections[1]
            .resolution
            .as_ref()
            .map(|(event_id, resolved)| (*event_id, resolved.outcome)),
        Some((resolved_id, ScopeOutcome::Accepted))
    );
    let required = required_parties(owner, member, &snapshot.access.facts);
    assert_eq!(
        state
            .objections
            .iter()
            .map(|record| objection_status(record, &required, &snapshot.access.facts))
            .collect::<Vec<_>>(),
        [ObjectionStatus::Rejected, ObjectionStatus::Accepted]
    );
    let (_, reconsiderations) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &reconsiderations),
        OfficialAgreementState::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 5,
        }
    );

    // The cause reads as the same participation sentence on the official
    // reconsideration and as its own S-09 row with the objection's reason;
    // S-09 shows the new related member's reason and both decided objections.
    let sentence = format!(
        "Participation scope changed: {MEMBER_HANDLE} became a related member at Topic v5 after participation objection 2 was accepted."
    );
    let (content, _) = commands
        .official()
        .official_content(member, TOPIC)
        .await
        .unwrap();
    assert_eq!(
        content.reconsiderations[0]
            .causes
            .iter()
            .map(|cause| (cause.topic_version, cause.text.as_str(), cause.opened))
            .collect::<Vec<_>>(),
        [(5, sentence.as_str(), true)]
    );
    let in_party_order = |judgment: ScopeJudgmentWire| {
        parties
            .iter()
            .map(|party| {
                let handle = if *party == owner {
                    OWNER_HANDLE
                } else {
                    MEMBER_HANDLE
                };
                (handle.to_owned(), judgment)
            })
            .collect::<Vec<_>>()
    };
    for viewer in [owner, member] {
        let (review, _) = commands
            .impact()
            .read_reflected(viewer, TOPIC)
            .await
            .unwrap();
        let row = review
            .changes
            .iter()
            .find(|change| change.scope_objection == Some(2))
            .expect("participation_scope_objection: acceptance row");
        assert_eq!(row.kinds, [ImpactCauseKindWire::ParticipationScopeAccepted]);
        assert_eq!(
            row.causes,
            [format!("{MEMBER_HANDLE} became a related member after participation objection 2 was accepted by every required party.")]
        );
        assert_eq!(row.reason.as_deref(), Some(SECOND_REASON));
        assert_eq!(row.changed_by, None);
        assert_eq!(row.material_id, None);
        assert_eq!(
            row.official.and_then(|official| official.reconsideration),
            Some(ImpactReconsiderationWire {
                reconsideration: 1,
                opened_by_this_change: true,
            })
        );
        assert_eq!(
            review.scope.related,
            [
                RelatedMemberWire {
                    handle: MEMBER_HANDLE.into(),
                    reason: SECOND_REASON.into(),
                },
                RelatedMemberWire {
                    handle: OWNER_HANDLE.into(),
                    reason: "Owns the pilot".into(),
                },
            ]
        );
        assert!(!review.scope.viewer_may_raise);
        assert_eq!(review.scope.viewer_open_objection, None);
        assert_eq!(
            review
                .scope
                .objections
                .iter()
                .map(|objection| (
                    objection.objection,
                    objection.status,
                    objection.objector.as_str(),
                    objection.viewer_may_judge,
                    objection.resolution.as_ref().map(|resolution| (
                        resolution.outcome,
                        resolution.topic_version,
                        resolution.related_from_topic_version,
                        resolution
                            .judgments
                            .iter()
                            .map(|judgment| (judgment.party.clone(), judgment.judgment))
                            .collect::<Vec<_>>()
                    ))
                ))
                .collect::<Vec<_>>(),
            [
                (
                    2,
                    ScopeObjectionStatusWire::Accepted,
                    MEMBER_HANDLE,
                    false,
                    Some((
                        ScopeOutcomeWire::Accepted,
                        3,
                        Some(5),
                        in_party_order(ScopeJudgmentWire::Accept)
                    ))
                ),
                (
                    1,
                    ScopeObjectionStatusWire::Rejected,
                    MEMBER_HANDLE,
                    false,
                    Some((
                        ScopeOutcomeWire::Rejected,
                        3,
                        None,
                        in_party_order(ScopeJudgmentWire::Reject)
                    ))
                ),
            ]
        );
    }

    // The accepting command replays its receipt without a commit; the same
    // command id with another reason conflicts; a decided objection refuses
    // a new judgment; the member's first raise, retried now that the member
    // is related, is refused before any replay.
    let batches = observed.count();
    let ledger = replay(&p, "participation_scope_objection: replay").await;
    let replayed = commands
        .judge(
            None,
            owner,
            0x5A035,
            (2, 2),
            ScopeJudgment::Accept,
            OWNER_ACCEPT,
        )
        .await
        .expect("participation_scope_objection: replay");
    assert_eq!(
        (outcome_of(&replayed), replayed.cursor.clone()),
        (outcome_of(&accepted), accepted.cursor.clone())
    );
    assert_eq!(
        commands
            .judge(
                None,
                owner,
                0x5A035,
                (2, 2),
                ScopeJudgment::Accept,
                "Another reason"
            )
            .await
            .map(|receipt| outcome_of(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(
        commands
            .judge(
                None,
                owner,
                0x5A036,
                (1, 5),
                ScopeJudgment::Accept,
                OWNER_ACCEPT
            )
            .await
            .map(|receipt| outcome_of(&receipt)),
        invalid(ScopeObjectionError::Resolved)
    );
    assert_eq!(
        commands
            .raise(0x5A031, IMPACT, REASON)
            .await
            .map(|receipt| outcome_of(&receipt)),
        invalid(ScopeObjectionError::AlreadyRelated)
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        replay(&p, "participation_scope_objection: replay")
            .await
            .events,
        ledger.events
    );

    // A judgment on a snapshot taken before a relation (the CLI path)
    // commits conflicts on the topic stream and writes nothing; judged again
    // on fresh facts the objection is superseded and nothing is attempted.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x5A200, 0x5A200);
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
        .raise(0x5A040, IMPACT, REASON)
        .await
        .expect("participation_scope_objection: conflict fixture");
    let pinned = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    crate::handle_membership(
        p.commit.as_ref(),
        p.access.clone(),
        &ids,
        clock.as_ref(),
        &human(owner),
        crate::MembershipRequest {
            command_id: fixture_uuid(0x5A041),
            topic_id: TOPIC,
            member_id: member,
            action: crate::MembershipAction::Relate {
                reason: "Runs the rollout".into(),
            },
        },
    )
    .await
    .expect("participation_scope_objection: competing relation");
    let before = replay(&p, "participation_scope_objection: relation conflict").await;
    assert_eq!(
        commands
            .judge(
                Some(pinned),
                owner,
                0x5A042,
                (1, 2),
                ScopeJudgment::Accept,
                OWNER_ACCEPT
            )
            .await
            .map(|receipt| outcome_of(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert!(failed.topic_guard.is_none());
    assert_eq!(declarations(&failed)[&TOPIC], 3);
    assert_eq!(failed.events.len(), 5);
    assert_eq!(
        replay(&p, "participation_scope_objection: relation conflict")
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
            .judge(
                None,
                owner,
                0x5A042,
                (1, 2),
                ScopeJudgment::Accept,
                OWNER_ACCEPT
            )
            .await
            .map(|receipt| outcome_of(&receipt)),
        invalid(ScopeObjectionError::Superseded)
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(p.reader.load_events(objections).await.unwrap().len(), 2);

    // Every fault rolls back the whole raise and the whole acceptance (four
    // streams), content and receipt included.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x5A300, 0x5A300);
        let live = ObservedCommit::new(p.commit.clone(), false);
        Commands {
            p: &p,
            commit: &live,
            ids: &ids,
            clock: &clock,
            owner,
            member,
        }
        .register(0x5A050)
        .await
        .expect("participation_scope_objection: fault fixture");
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
                .raise(0x5A051, IMPACT, REASON)
                .await
                .map(|receipt| outcome_of(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let raise = capture.last();
        assert_eq!(raise.events.len(), 2);
        rolled_back(h, &p, &raise, stage).await;
        assert_eq!(p.reader.load_events(objections).await.unwrap().len(), 2);
        assert_eq!(
            capturing
                .judge(
                    None,
                    owner,
                    0x5A052,
                    (1, 2),
                    ScopeJudgment::Accept,
                    OWNER_ACCEPT
                )
                .await
                .map(|receipt| outcome_of(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let acceptance = capture.last();
        assert_eq!(acceptance.events.len(), 6);
        assert!(matches!(
            &acceptance.events[5].event,
            DomainEvent::Execution(ExecutionEvent::JudgmentRequested(event))
                if event.effect == JudgmentRequestEffect::Halted
        ));
        rolled_back(h, &p, &acceptance, stage).await;
        for (stream, stored) in [(objections, 4), (TOPIC, 5), (official, 2), (executions, 2)] {
            assert_eq!(p.reader.load_events(stream).await.unwrap().len(), stored);
        }
        replay(&p, "participation_scope_objection: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "participation_scope_objection: raised attributed rejected reraised accepted_reaction related_reason cause_reads replay digest_conflict replay_authorized relation_conflict rollback\n",
    );
}
