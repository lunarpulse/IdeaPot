// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 5 officialization, premise change and reconsideration persistence scenarios.

use super::*;

pub(super) const OFFICIALIZATION_TOPIC: Uuid = Uuid::from_u128(0x51000);
const OFFICIALIZATION_OWNER_STATEMENT: Uuid = Uuid::from_u128(0x51010);
const OFFICIALIZATION_MEMBER_STATEMENT: Uuid = Uuid::from_u128(0x51011);
const OFFICIALIZATION_DISSENT_STATEMENT: Uuid = Uuid::from_u128(0x51012);
const OFFICIALIZATION_WORDING: ContentRef = ContentRef {
    content_id: Uuid::from_u128(0x51020),
    version: 1,
};
const OFFICIALIZATION_CONDITIONS: ContentRef = ContentRef {
    content_id: Uuid::from_u128(0x51021),
    version: 1,
};
const OFFICIALIZATION_REASON: ContentRef = ContentRef {
    content_id: Uuid::from_u128(0x51022),
    version: 1,
};

pub(super) fn officialization_events(candidate: &mut CommitBatch, events: Vec<DomainEvent>) {
    assert_eq!(candidate.events.len(), events.len());
    for (recorded, event) in candidate.events.iter_mut().zip(events) {
        recorded.header.payload = canonicalize(&event);
        recorded.event = event;
    }
}

fn officialization_statement(
    statement_id: Uuid,
    member: Uuid,
    position: crate::DecisionPosition,
    reason: ContentRef,
) -> DomainEvent {
    DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
        schema_version: 1,
        statement_id,
        decision_id: crate::agreement::decision_stream_id(OFFICIALIZATION_TOPIC),
        topic_id: OFFICIALIZATION_TOPIC,
        member,
        wording_version: 1,
        topic_version: 4,
        position,
        reason,
        audience: crate::StatementAudience::Holder,
    })
}

/// Raw fixture at topic version 4: the owner opens the topic, admits the
/// member and relates both; the owner proposes wording v1 with conditions and
/// no uncertainty; both related members agree on v1 at topic version 4.
pub(super) async fn officialization_fixture(p: &PersistencePorts, owner: Uuid, member: Uuid) {
    let topic = OFFICIALIZATION_TOPIC;
    let mut membership = batch(owner, 0x51001, &[(topic, 0, 4)]);
    let reference = membership.content_writes[0].reference.clone();
    officialization_events(
        &mut membership,
        vec![
            DomainEvent::TopicOpened(crate::decide_open_topic(crate::OpenTopic {
                topic_id: topic,
                owner_id: owner,
                title: reference.clone(),
                purpose: reference.clone(),
            })),
            DomainEvent::TopicMemberAdmitted(crate::TopicMemberAdmitted {
                schema_version: 1,
                topic_id: topic,
                member_id: member,
            }),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: topic,
                member_id: owner,
                reason: reference.clone(),
            }),
            DomainEvent::TopicMemberRelated(crate::TopicMemberRelated {
                schema_version: 1,
                topic_id: topic,
                member_id: member,
                reason: reference,
            }),
        ],
    );
    p.commit
        .commit(membership)
        .await
        .expect("decision_officialization: membership fixture");
    let decision = crate::agreement::decision_stream_id(topic);
    let mut proposal = batch(owner, 0x51002, &[(decision, 0, 1)]);
    proposal.content_writes = vec![
        ContentWrite {
            reference: OFFICIALIZATION_WORDING,
            body: "Officialize the bounded pilot".into(),
        },
        ContentWrite {
            reference: OFFICIALIZATION_CONDITIONS,
            body: "Only reversible steps".into(),
        },
    ];
    officialization_events(
        &mut proposal,
        vec![DomainEvent::DecisionProposed(crate::DecisionProposed {
            schema_version: 1,
            decision_id: decision,
            topic_id: topic,
            topic_version: 4,
            wording: OFFICIALIZATION_WORDING,
            conditions: Some(OFFICIALIZATION_CONDITIONS),
            uncertainty: None,
            proposed_by: owner,
            premises: None,
        })],
    );
    p.commit
        .commit(proposal)
        .await
        .expect("decision_officialization: proposal fixture");
    let mut statements = batch(
        owner,
        0x51003,
        &[
            (OFFICIALIZATION_OWNER_STATEMENT, 0, 1),
            (OFFICIALIZATION_MEMBER_STATEMENT, 0, 1),
        ],
    );
    statements.content_writes = vec![ContentWrite {
        reference: OFFICIALIZATION_REASON,
        body: "Agreed on the pilot".into(),
    }];
    officialization_events(
        &mut statements,
        vec![
            officialization_statement(
                OFFICIALIZATION_OWNER_STATEMENT,
                owner,
                crate::DecisionPosition::Agree,
                OFFICIALIZATION_REASON,
            ),
            officialization_statement(
                OFFICIALIZATION_MEMBER_STATEMENT,
                member,
                crate::DecisionPosition::Agree,
                OFFICIALIZATION_REASON,
            ),
        ],
    );
    p.commit
        .commit(statements)
        .await
        .expect("decision_officialization: statement fixture");
}

/// Story 5.1: officializing appends exactly one `DecisionOfficialized` to the
/// topic's own official stream (never the topic, decision or statement
/// streams), attributed to the topic so the one workbench snapshot carries it
/// and the official read folds it identically on every backend. A replay
/// returns the first receipt, another command finds the wording already
/// official, a statement committed after the judged snapshot trips the topic
/// guard, and every commit fault rolls back both event and receipt.
pub(super) async fn decision_officialization(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::official::{
        officialize_decision, OfficialContentService, OfficialMemberRecord,
        OfficializeDecisionRequest,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::TopicCommandPorts;
    use crate::{AgreementError, DecisionOfficialized, OfficialAgreement};
    use ideapot_kernel::sha2::{Digest, Sha256};

    /// Hands every command the snapshot taken before a competing commit.
    struct PinnedWorkbench(WorkbenchSnapshot);
    #[async_trait]
    impl WorkbenchReadPort for PinnedWorkbench {
        async fn workbench_snapshot(
            &self,
            topic_id: Uuid,
        ) -> Result<Option<WorkbenchSnapshot>, PortError> {
            Ok((self.0.access.facts.topic_id == topic_id).then(|| self.0.clone()))
        }
    }

    let topic = OFFICIALIZATION_TOPIC;
    let decision = decision_stream_id(topic);
    let official = official_stream_id(topic);
    let human = |id: Uuid| crate::Principal {
        actor: Actor {
            kind: ActorKind::Human,
            id: id.to_string(),
        },
    };
    let request = |command: u128| OfficializeDecisionRequest {
        topic_id: topic,
        command_id: fixture_uuid(command),
        topic_version: 4,
        wording_version: 1,
    };
    let key = |principal: Uuid, command: u128| IdempotencyKey {
        principal_id: principal,
        command_type: "OfficializeDecision".into(),
        scope_marker: topic.to_string(),
        key: fixture_uuid(command),
    };
    let digest: [u8; 32] = {
        let mut hasher = Sha256::new();
        hasher.update(b"decision-officialize-v1");
        hasher.update(topic.as_bytes());
        hasher.update(4u64.to_be_bytes());
        hasher.update(1u64.to_be_bytes());
        hasher.finalize().into()
    };
    let mut related = [owner, member];
    related.sort();
    let statement_of = |who: Uuid| {
        if who == owner {
            OFFICIALIZATION_OWNER_STATEMENT
        } else {
            OFFICIALIZATION_MEMBER_STATEMENT
        }
    };
    let clock = Arc::new(FakeClock::new(51));

    // Officialized by the related member who is not the owner.
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let ids = FakeId::new(0x51100, 0x51100);
    let ports = TopicCommandPorts {
        commit: p.commit.as_ref(),
        reads: p.workbench.as_ref(),
        ids: &ids,
        clock: clock.as_ref(),
    };
    let receipt = officialize_decision(&ports, &human(member), request(0x51030))
        .await
        .expect("decision_officialization: officialize");
    assert_eq!(receipt.official_version, 1);
    assert!(!receipt.cursor.is_empty());
    let stream = p.reader.load_events(official).await.unwrap();
    assert_eq!(
        stream.len(),
        1,
        "decision_officialization: one official event"
    );
    let recorded = &stream[0];
    assert_eq!(
        recorded.event,
        DomainEvent::DecisionOfficialized(DecisionOfficialized {
            schema_version: 1,
            official_version: 1,
            decision_id: decision,
            topic_id: topic,
            wording_version: 1,
            topic_version: 4,
            wording: OFFICIALIZATION_WORDING,
            conditions: Some(OFFICIALIZATION_CONDITIONS),
            uncertainty: None,
            agreements: related
                .iter()
                .map(|who| OfficialAgreement {
                    member: *who,
                    statement_id: statement_of(*who),
                })
                .collect(),
            officialized_by: member,
        })
    );
    assert_eq!(recorded.header.event_id, fixture_uuid(0x51100));
    assert_eq!(recorded.header.causation_id, fixture_uuid(0x51030));
    assert_eq!(recorded.header.correlation_id, fixture_uuid(0x51030));
    assert_eq!(recorded.header.actor, human(member).actor);
    assert_eq!(recorded.header.recorded_at, 51_000);
    assert_eq!(recorded.header.stream_id, official);
    assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
    // Nothing is written to the topic, decision or statement streams.
    assert_eq!(p.reader.load_events(topic).await.unwrap().len(), 4);
    assert_eq!(p.reader.load_events(decision).await.unwrap().len(), 1);
    for statement in [
        OFFICIALIZATION_OWNER_STATEMENT,
        OFFICIALIZATION_MEMBER_STATEMENT,
    ] {
        assert_eq!(p.reader.load_events(statement).await.unwrap().len(), 1);
    }

    assert_eq!(workbench_topic_of(&recorded.event), Some(topic));
    let snapshot = p
        .workbench
        .workbench_snapshot(topic)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(snapshot.access.facts.version, 4);
    assert_eq!(snapshot.events.last(), Some(recorded));
    let service = OfficialContentService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let (content, position) = service.official_content(owner, topic).await.unwrap();
    assert_eq!(position, snapshot.access.authorization_position);
    assert_eq!(content.topic_id, topic);
    assert_eq!(content.topic_version, 4);
    assert_eq!(content.current_wording_version, Some(1));
    assert_eq!(content.records.len(), 1);
    let record = &content.records[0];
    assert_eq!(record.official_version, 1);
    assert_eq!(record.event_id, recorded.header.event_id);
    assert_eq!(record.decision_id, decision);
    assert_eq!(record.wording_version, 1);
    assert_eq!(record.topic_version, 4);
    assert_eq!(record.wording_ref, OFFICIALIZATION_WORDING);
    assert_eq!(record.wording, "Officialize the bounded pilot");
    assert_eq!(record.conditions_ref, Some(OFFICIALIZATION_CONDITIONS));
    assert_eq!(record.conditions.as_deref(), Some("Only reversible steps"));
    assert_eq!(record.uncertainty_ref, None);
    assert_eq!(record.uncertainty, None);
    assert_eq!(record.officialized_at_micros, 51_000);
    // Backends differ only in which accounts carry handles; the naming rule
    // (a current member's handle, otherwise "a former member") is the same.
    let name = |who: Uuid| {
        snapshot
            .handles
            .get(&who)
            .cloned()
            .unwrap_or_else(|| "a former member".into())
    };
    let mut agreements: Vec<OfficialMemberRecord> = related
        .iter()
        .map(|who| OfficialMemberRecord {
            member_id: *who,
            statement_id: Some(statement_of(*who)),
            handle: name(*who),
        })
        .collect();
    agreements.sort_by(|left, right| left.handle.cmp(&right.handle));
    assert_eq!(record.agreements, agreements);
    assert_eq!(
        record.officialized_by,
        OfficialMemberRecord {
            member_id: member,
            statement_id: None,
            handle: name(member),
        }
    );
    assert_eq!(
        service.official_content(member, topic).await.unwrap(),
        (content.clone(), position),
        "decision_officialization: every current member reads the same record"
    );
    for (viewer, topic_id) in [
        (Uuid::from_u128(0x51099), topic),
        (owner, Uuid::from_u128(0x51098)),
    ] {
        assert_eq!(
            service.official_content(viewer, topic_id).await,
            Err(WorkbenchError::NotFound),
            "decision_officialization: outsiders and missing topics look alike"
        );
    }

    assert_eq!(
        officialize_decision(&ports, &human(member), request(0x51030)).await,
        Ok(receipt.clone()),
        "decision_officialization: the same command replays its receipt"
    );
    assert_eq!(
        officialize_decision(
            &ports,
            &human(member),
            OfficializeDecisionRequest {
                topic_version: 3,
                ..request(0x51030)
            },
        )
        .await,
        Err(WorkbenchError::Conflict),
        "decision_officialization: the same command id with other versions"
    );
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 1);

    assert_eq!(
        officialize_decision(&ports, &human(owner), request(0x51031)).await,
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&AgreementError::AlreadyOfficial)
        ))
    );
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 1);
    assert!(p
        .commit
        .lookup_idempotent(&key(owner, 0x51031), digest)
        .await
        .unwrap()
        .is_none());
    replay(&p, "decision_officialization")
        .await
        .validate_gap_free()
        .unwrap();

    // A related member's Dissent on a new statement stream after the judged
    // snapshot: no expected version names it, the topic guard does.
    let p = h.fresh().await;
    officialization_fixture(&p, owner, member).await;
    let pinned = PinnedWorkbench(
        p.workbench
            .workbench_snapshot(topic)
            .await
            .unwrap()
            .unwrap(),
    );
    let dissent_reason = ContentRef {
        content_id: Uuid::from_u128(0x51023),
        version: 1,
    };
    let mut dissent = batch(owner, 0x51004, &[(OFFICIALIZATION_DISSENT_STATEMENT, 0, 1)]);
    dissent.content_writes = vec![ContentWrite {
        reference: dissent_reason.clone(),
        body: "The pilot scope changed".into(),
    }];
    officialization_events(
        &mut dissent,
        vec![officialization_statement(
            OFFICIALIZATION_DISSENT_STATEMENT,
            member,
            crate::DecisionPosition::Dissent,
            dissent_reason,
        )],
    );
    p.commit.commit(dissent).await.unwrap();
    let ids = FakeId::new(0x51200, 0x51200);
    let before = replay(&p, "decision_officialization: guard").await;
    assert_eq!(
        officialize_decision(
            &TopicCommandPorts {
                commit: p.commit.as_ref(),
                reads: &pinned,
                ids: &ids,
                clock: clock.as_ref(),
            },
            &human(owner),
            request(0x51032),
        )
        .await,
        Err(WorkbenchError::Conflict),
        "decision_officialization: guard after the judged snapshot"
    );
    assert_eq!(
        replay(&p, "decision_officialization: guard").await.events,
        before.events
    );
    assert!(p.reader.load_events(official).await.unwrap().is_empty());
    assert!(p
        .commit
        .lookup_idempotent(&key(owner, 0x51032), digest)
        .await
        .unwrap()
        .is_none());
    // Judged again on the current snapshot, the Dissent blocks consensus.
    assert_eq!(
        officialize_decision(
            &TopicCommandPorts {
                commit: p.commit.as_ref(),
                reads: p.workbench.as_ref(),
                ids: &ids,
                clock: clock.as_ref(),
            },
            &human(owner),
            request(0x51032),
        )
        .await,
        Err(WorkbenchError::Invalid(
            crate::services::refusal::Refuse::code(&AgreementError::NotConsensus)
        ))
    );
    assert!(p.reader.load_events(official).await.unwrap().is_empty());

    for stage in [
        CommitStage::AfterFirstEvent,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        officialization_fixture(&p, owner, member).await;
        let ids = FakeId::new(0x51300, 0x51300);
        let ports = TopicCommandPorts {
            commit: p.commit.as_ref(),
            reads: p.workbench.as_ref(),
            ids: &ids,
            clock: clock.as_ref(),
        };
        let before = replay(&p, "decision_officialization: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert_eq!(
            officialize_decision(&ports, &human(member), request(0x51033)).await,
            Err(WorkbenchError::Unavailable),
            "decision_officialization fault_{stage:?}"
        );
        let rolled_back = replay(&p, "decision_officialization: rollback").await;
        assert_eq!(
            rolled_back.events, before.events,
            "decision_officialization fault_{stage:?}: ledger rolls back"
        );
        assert!(p.reader.load_events(official).await.unwrap().is_empty());
        assert!(
            p.commit
                .lookup_idempotent(&key(member, 0x51033), digest)
                .await
                .unwrap()
                .is_none(),
            "decision_officialization fault_{stage:?}: no receipt"
        );
        let retried = officialize_decision(&ports, &human(member), request(0x51033))
            .await
            .unwrap();
        assert_eq!(retried.official_version, 1);
        assert_eq!(p.reader.load_events(official).await.unwrap().len(), 1);
    }
    transcript.push_str(
        "decision_officialization: official_stream attributed replay already_official guard_conflict rollback\n",
    );
}

/// Story 5.4: a person links premise P (citing Topic members material M,
/// `P DependsOn Q`) to wording v1. Reviewing unlinked U leaves the topic as
/// it is; changing Q advances it once with a `PremiseChanged` cause and
/// invalidates the current alignment; revising M keeps the direct material
/// advance and adds a premise advance (+2). Every review declares the decision
/// stream and every chain claim stream, so a `DependsOn` committed after the
/// judged snapshot conflicts; the retried command replays its receipt. The
/// recorded premise changes and their S-08 texts fold the same on every backend.
pub(super) async fn decision_premise_change(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::premise::recorded_changes;
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::{PremiseHit, PremiseSourceKind, RecordedPremiseChange};
    use ideapot_wire::agreement::{AgreementActionWire, AgreementCommandWire};
    use ideapot_wire::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire};

    const TOPIC: Uuid = Uuid::from_u128(0x54000);
    const MATERIAL: Uuid = Uuid::from_u128(0x54001);
    const PREMISE: Uuid = Uuid::from_u128(0x54002);
    const DEPENDENCY: Uuid = Uuid::from_u128(0x54003);
    const UNLINKED: Uuid = Uuid::from_u128(0x54004);
    const ALIGNMENT: Uuid = Uuid::from_u128(0x54005);

    fn human(id: Uuid) -> crate::Principal {
        crate::Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: id.to_string(),
            },
        }
    }
    /// Hands a command the snapshot taken before a competing commit.
    struct PinnedWorkbench(WorkbenchSnapshot);
    #[async_trait]
    impl WorkbenchReadPort for PinnedWorkbench {
        async fn workbench_snapshot(
            &self,
            topic_id: Uuid,
        ) -> Result<Option<WorkbenchSnapshot>, PortError> {
            Ok((self.0.access.facts.topic_id == topic_id).then(|| self.0.clone()))
        }
    }
    /// Records every candidate batch so declarations and reactions are exact.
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
            self.batches.lock().unwrap().push(candidate.clone());
            self.inner.commit(candidate).await
        }
    }
    impl ObservedCommit {
        fn last(&self) -> CommitBatch {
            self.batches.lock().unwrap().last().unwrap().clone()
        }
        fn count(&self) -> usize {
            self.batches.lock().unwrap().len()
        }
    }
    fn declarations(candidate: &CommitBatch) -> BTreeMap<Uuid, u64> {
        candidate
            .expected_versions
            .iter()
            .map(|expected| (expected.stream_id, expected.version))
            .collect()
    }
    /// One workbench command through the real service and the observed commit.
    struct Commands<'a> {
        p: &'a PersistencePorts,
        commit: &'a ObservedCommit,
        ids: &'a FakeId,
        clock: &'a FakeClock,
    }
    impl Commands<'_> {
        async fn workbench(
            &self,
            reads: Arc<dyn WorkbenchReadPort>,
            who: Uuid,
            command: u128,
            action: WorkbenchActionWire,
        ) -> Result<WorkbenchResultWire, WorkbenchError> {
            crate::handle_workbench(
                crate::WorkbenchCommandPorts {
                    commit: self.commit,
                    reads,
                    access: self.p.access.clone(),
                    blobs: &crate::testkit::blob_memory::MemoryBlobStore::new(),
                    content_store: self.p.content.as_ref(),
                    extraction: &crate::testkit::extraction_stub::StubExtractionPort::new(),
                    ids: self.ids,
                    clock: self.clock,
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
    }
    let review = |claim_id: Uuid, version: u64, state: &str, result: &str| {
        WorkbenchActionWire::ReviewClaim {
            claim_id,
            version,
            condition: None,
            state: state.into(),
            evidence: Vec::new(),
            result: result.into(),
            interprets: None,
        }
    };
    let reference = |counter: u128| ContentRef {
        content_id: Uuid::from_u128(0x54020 + counter),
        version: 1,
    };
    let decision = decision_stream_id(TOPIC);
    // Story 5.8: every cause batch declares the official stream at its s1
    // version (0 without an official record), whether or not it opens.
    let official = official_stream_id(TOPIC);
    let premise_cause = |event_id: Uuid| crate::ChangeCause {
        kind: crate::ChangeCauseKind::PremiseChanged,
        target: crate::ChangeTarget::Decision { id: decision },
        event_id,
    };

    // Raw fixture at topic version 4 (account-backed principals only): both
    // members related, Topic members material M, claims Q, U and P (a
    // conditional assumption citing M, `P DependsOn Q`) and one alignment.
    let p = h.fresh().await;
    let mut seed = batch(
        owner,
        0x54050,
        &[
            (TOPIC, 0, 4),
            (MATERIAL, 0, 1),
            (DEPENDENCY, 0, 1),
            (UNLINKED, 0, 1),
            (PREMISE, 0, 2),
            (ALIGNMENT, 0, 1),
        ],
    );
    seed.content_writes = [
        "Premise pilot",
        "Decide the pilot",
        "Owns the pilot",
        "Pilot log",
        "Day one notes",
        "Teams keep meeting notes",
        "The office has two floors",
        "Most decisions are written down",
        "Confirm with the decision log audit",
        "Understood the pilot",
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
            DomainEvent::ClaimRecorded(claim(DEPENDENCY, reference(5))),
            DomainEvent::ClaimRecorded(claim(UNLINKED, reference(6))),
            DomainEvent::ClaimRecorded(crate::ClaimRecorded {
                state: crate::EpistemicState::ConditionalAssumption,
                evidence: vec![crate::MaterialCitation {
                    material_id: MATERIAL,
                    version: 1,
                }],
                condition: Some(reference(8)),
                ..claim(PREMISE, reference(7))
            }),
            DomainEvent::ClaimRelated(crate::ClaimRelated {
                schema_version: 1,
                claim_id: PREMISE,
                topic_id: TOPIC,
                related_claim_id: DEPENDENCY,
                kind: crate::RelationKind::DependsOn,
                recorded_by: owner,
            }),
            DomainEvent::AlignmentRecorded(crate::AlignmentRecorded {
                schema_version: 1,
                alignment_id: ALIGNMENT,
                topic_id: TOPIC,
                member: owner,
                topic_version: 4,
                answers: vec![],
                reason: reference(9),
                outcome: crate::AlignmentOutcome::Aligned,
                personal: None,
            }),
        ],
    );
    p.commit
        .commit(seed)
        .await
        .expect("decision_premise_change: seed");
    let clock = Arc::new(FakeClock::new(54));
    let ids = FakeId::new(0x54100, 0x54100);
    let observed = ObservedCommit {
        inner: p.commit.clone(),
        batches: std::sync::Mutex::new(Vec::new()),
    };
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: clock.as_ref(),
    };
    let topic_reader = p.reader.clone();
    let topic_events = || {
        let reader = topic_reader.clone();
        async move { reader.load_events(TOPIC).await.unwrap() }
    };

    // A person links P; the stored wording carries exactly that premise.
    crate::handle_agreement(
        &observed,
        p.workbench.clone(),
        p.access.clone(),
        &ids,
        clock.as_ref(),
        &human(owner),
        AgreementCommandWire {
            command_id: fixture_uuid(0x54011),
            topic_id: TOPIC,
            action: AgreementActionWire::ProposeDecision {
                topic_version: 4,
                wording: "Adopt a written-decision pilot".into(),
                conditions: String::new(),
                uncertainty: String::new(),
                premises: vec![PREMISE],
            },
        },
    )
    .await
    .expect("decision_premise_change: propose");
    let proposed = p.reader.load_events(decision).await.unwrap();
    assert_eq!(proposed.len(), 1);
    let DomainEvent::DecisionProposed(proposal) = &proposed[0].event else {
        panic!("decision_premise_change: proposal")
    };
    assert_eq!(proposal.premises, Some(vec![PREMISE]));
    assert_eq!(proposed[0].header.payload, canonicalize(&proposed[0].event));
    assert_eq!(workbench_topic_of(&proposed[0].event), Some(TOPIC));

    // Unlinked U: only the review is written, yet the judged decision and
    // chain claim streams are declared; no topic-wide guard.
    let before = replay(&p, "decision_premise_change: unlinked").await;
    commands
        .workbench(
            p.workbench.clone(),
            member,
            0x54012,
            review(UNLINKED, 1, "If premise", "The floors were counted"),
        )
        .await
        .expect("decision_premise_change: unlinked review");
    let unlinked = observed.last();
    assert!(unlinked.topic_guard.is_none());
    assert_eq!(unlinked.events.len(), 1);
    assert!(matches!(
        unlinked.events[0].event,
        DomainEvent::ClaimReviewed(_)
    ));
    assert_eq!(
        declarations(&unlinked),
        [
            (TOPIC, 4),
            (UNLINKED, 1),
            (decision, 1),
            (PREMISE, 2),
            (DEPENDENCY, 1)
        ]
        .into()
    );
    assert_eq!(
        replay(&p, "decision_premise_change: unlinked")
            .await
            .events
            .len(),
        before.events.len() + 1
    );
    assert_eq!(topic_events().await.len(), 4);
    assert_eq!(p.reader.load_events(ALIGNMENT).await.unwrap().len(), 1);

    // Q changes state: the review, one `PremiseChanged` advance and the
    // current alignment's invalidation, all caused by the review.
    commands
        .workbench(
            p.workbench.clone(),
            member,
            0x54013,
            review(DEPENDENCY, 1, "If premise", "Notes are kept only sometimes"),
        )
        .await
        .expect("decision_premise_change: chain review");
    let advanced = observed.last();
    assert!(advanced.topic_guard.is_none());
    assert_eq!(
        declarations(&advanced),
        [
            (TOPIC, 4),
            (DEPENDENCY, 1),
            (decision, 1),
            (PREMISE, 2),
            (ALIGNMENT, 1),
            (official, 0)
        ]
        .into()
    );
    assert_eq!(advanced.events.len(), 3);
    let review_id = advanced.events[0].header.event_id;
    assert!(matches!(
        &advanced.events[0].event,
        DomainEvent::ClaimReviewed(event) if event.claim_id == DEPENDENCY
    ));
    assert_eq!(
        advanced.events[1].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: None,
            material_version: None,
            cause: Some(premise_cause(review_id)),
            advanced_by: member,
        })
    );
    assert_eq!(
        advanced.events[2].event,
        DomainEvent::AlignmentInvalidated(crate::AlignmentInvalidated {
            schema_version: 1,
            alignment_id: ALIGNMENT,
            topic_id: TOPIC,
            member: owner,
            topic_version: 5,
            material_id: None,
            material_version: None,
            cause: Some(premise_cause(review_id)),
        })
    );
    for (stream, recorded) in [DEPENDENCY, TOPIC, ALIGNMENT]
        .into_iter()
        .zip(&advanced.events)
    {
        assert_eq!(recorded.header.stream_id, stream);
        assert_eq!(
            p.reader.load_events(stream).await.unwrap().last(),
            Some(recorded),
            "decision_premise_change: stored reaction round-trips"
        );
    }
    for reaction in &advanced.events[1..] {
        assert_eq!(reaction.header.causation_id, review_id);
    }
    assert_eq!(topic_events().await.len(), 5);

    // M is cited by P: the direct material advance stays, then one premise
    // advance; the alignment is already invalidated.
    commands
        .workbench(
            p.workbench.clone(),
            owner,
            0x54014,
            WorkbenchActionWire::ReviseMaterial {
                material_id: MATERIAL,
                version: 1,
                filename: "pilot-log.md".into(),
                body: "Day two notes".into(),
                reason: "Added day two".into(),
                attachment: None,
                interpretation: None,
                position: None,
            },
        )
        .await
        .expect("decision_premise_change: material revision");
    let revised = observed.last();
    assert!(revised.topic_guard.is_none());
    assert_eq!(
        declarations(&revised),
        [
            (TOPIC, 5),
            (MATERIAL, 1),
            (decision, 1),
            (PREMISE, 2),
            (DEPENDENCY, 2),
            (official, 0)
        ]
        .into()
    );
    assert_eq!(revised.events.len(), 3);
    let revision_id = revised.events[0].header.event_id;
    assert!(matches!(
        &revised.events[0].event,
        DomainEvent::MaterialRevised(event) if event.material_id == MATERIAL && event.version == 2
    ));
    assert_eq!(
        revised.events[1].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: Some(MATERIAL),
            material_version: Some(2),
            cause: Some(crate::ChangeCause {
                kind: crate::ChangeCauseKind::MaterialRevised,
                target: crate::ChangeTarget::Material { id: MATERIAL },
                event_id: revision_id,
            }),
            advanced_by: owner,
        })
    );
    assert_eq!(
        revised.events[2].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: None,
            material_version: None,
            cause: Some(premise_cause(revision_id)),
            advanced_by: owner,
        })
    );
    for reaction in &revised.events[1..] {
        assert_eq!(reaction.header.causation_id, revision_id);
    }
    let stored_topic = topic_events().await;
    assert_eq!(stored_topic.len(), 7);
    assert_eq!(stored_topic[5..], revised.events[1..]);
    assert_eq!(p.reader.load_events(ALIGNMENT).await.unwrap().len(), 2);

    // Every backend re-derives the same verified changes from its ledger.
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    let review_change = RecordedPremiseChange {
        cause: premise_cause(review_id),
        topic_version: 5,
        hit: PremiseHit {
            wording_versions: vec![1],
            premise: PREMISE,
            path: vec![PREMISE, DEPENDENCY],
            material: None,
        },
        previous_state: Some(crate::EpistemicState::Uncertainty),
        state: Some(crate::EpistemicState::IfPremise),
        corrected: false,
        source: PremiseSourceKind::Review,
        recorded_at: advanced.events[0].header.recorded_at,
    };
    let material_change = RecordedPremiseChange {
        cause: premise_cause(revision_id),
        topic_version: 7,
        hit: PremiseHit {
            wording_versions: vec![1],
            premise: PREMISE,
            path: vec![PREMISE],
            material: Some(MATERIAL),
        },
        previous_state: None,
        state: None,
        corrected: false,
        source: PremiseSourceKind::MaterialRevised { version: 2 },
        recorded_at: revised.events[0].header.recorded_at,
    };
    assert_eq!(
        recorded_changes(&snapshot),
        vec![review_change.clone(), material_change.clone()]
    );
    let agreement = crate::TopicAgreementService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let wording = agreement
        .read(owner, TOPIC)
        .await
        .unwrap()
        .decision
        .expect("decision_premise_change: current wording");
    assert_eq!(
        wording
            .premises
            .iter()
            .map(|premise| premise.claim_id)
            .collect::<Vec<_>>(),
        [PREMISE]
    );
    let premise_review = wording
        .premise_review
        .clone()
        .expect("decision_premise_change: premise review");
    assert!(premise_review.review_needed);
    assert_eq!(
        premise_review
            .changes
            .iter()
            .map(|change| (
                change.topic_version,
                change.premise_claim_id,
                change.text.as_str(),
                change.path.clone()
            ))
            .collect::<Vec<_>>(),
        [
            (
                5,
                PREMISE,
                "Premise changed — review needed: “Teams keep meeting notes”, on which decision premise “Most decisions are written down” depends, changed from Uncertainty to If premise at Topic v5.",
                vec![
                    "Most decisions are written down".to_string(),
                    "Teams keep meeting notes".to_string()
                ]
            ),
            (
                7,
                PREMISE,
                "Premise changed — review needed: “Pilot log” changed from v1 to v2 at Topic v7; it is cited by decision premise “Most decisions are written down”.",
                vec!["Most decisions are written down".to_string()]
            ),
        ]
    );
    assert_eq!(
        agreement.read(member, TOPIC).await.unwrap().decision,
        Some(wording),
        "decision_premise_change: every member reads the same premises"
    );

    // A `DependsOn` from P committed after the judged snapshot moves P's
    // stream: the pinned review conflicts with nothing written.
    let pinned: Arc<dyn WorkbenchReadPort> = Arc::new(PinnedWorkbench(snapshot));
    commands
        .workbench(
            p.workbench.clone(),
            owner,
            0x54015,
            WorkbenchActionWire::RelateClaim {
                claim_id: PREMISE,
                related_claim_id: UNLINKED,
                kind: "Depends on".into(),
            },
        )
        .await
        .expect("decision_premise_change: relate");
    let before = replay(&p, "decision_premise_change: conflict").await;
    let retried = review(DEPENDENCY, 2, "Uncertainty", "Notes are kept again");
    assert_eq!(
        commands
            .workbench(pinned, member, 0x54016, retried.clone())
            .await,
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert_eq!(declarations(&failed)[&PREMISE], 2);
    assert_eq!(
        replay(&p, "decision_premise_change: conflict").await.events,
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

    // The same command judged again on the new chain commits, then replays.
    let result = commands
        .workbench(p.workbench.clone(), member, 0x54016, retried.clone())
        .await
        .expect("decision_premise_change: retried review");
    let committed = observed.last();
    assert_eq!(
        declarations(&committed),
        [
            (TOPIC, 7),
            (DEPENDENCY, 2),
            (decision, 1),
            (PREMISE, 3),
            (UNLINKED, 2),
            (official, 0)
        ]
        .into()
    );
    assert_eq!(committed.events.len(), 2);
    let retried_id = committed.events[0].header.event_id;
    assert_eq!(
        committed.events[1].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: None,
            material_version: None,
            cause: Some(premise_cause(retried_id)),
            advanced_by: member,
        })
    );
    let batches = observed.count();
    let ledger = replay(&p, "decision_premise_change: replay").await;
    assert_eq!(
        commands
            .workbench(p.workbench.clone(), member, 0x54016, retried)
            .await,
        Ok(result),
        "decision_premise_change: the same command replays its receipt"
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        replay(&p, "decision_premise_change: replay").await.events,
        ledger.events
    );
    assert_eq!(topic_events().await.len(), 8);
    let snapshot = p
        .workbench
        .workbench_snapshot(TOPIC)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        recorded_changes(&snapshot),
        vec![
            review_change,
            material_change,
            RecordedPremiseChange {
                cause: premise_cause(retried_id),
                topic_version: 8,
                hit: PremiseHit {
                    wording_versions: vec![1],
                    premise: PREMISE,
                    path: vec![PREMISE, DEPENDENCY],
                    material: None,
                },
                previous_state: Some(crate::EpistemicState::IfPremise),
                state: Some(crate::EpistemicState::Uncertainty),
                corrected: false,
                source: PremiseSourceKind::Review,
                recorded_at: committed.events[0].header.recorded_at,
            },
        ]
    );
    ledger.validate_gap_free().unwrap();
    transcript.push_str("decision_premise_change: unlinked_no_advance premise_advance material_double_advance chain_conflict replay\n");
}

/// Story 5.8: a recorded cause opens reconsideration of the current official
/// record in the cause's own batch on the topic's official stream, attributed
/// to the topic; a cause while one is open adds only the official stream
/// declaration; the last related member's "no change needed" confirmation
/// closes it in its own batch; a new cause opens the next one from the closed
/// topic version; re-officialization closes by fold alone. Replays, a cause
/// judged before a competing officialization, a confirmation judged before a
/// competing one and every commit fault behave the same on every backend.
pub(super) async fn decision_reconsideration(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    use crate::agreement::{decision_stream_id, official_stream_id};
    use crate::services::official::{
        officialize_decision, OfficialContentService, OfficializationReceipt,
        OfficializeDecisionRequest,
    };
    use crate::services::reconsideration::{
        confirm_no_change_needed, fold_reconsiderations, official_agreement_state,
        ConfirmNoChangeRequest, NoChangeReceipt, OfficialAgreementState, ReconsiderationStatus,
    };
    use crate::services::workbench::WorkbenchError;
    use crate::testkit::determinism_fakes::{FakeClock, FakeId};
    use crate::TopicCommandPorts;
    use crate::{
        AgreedOfficial, Closure, NoChangeConfirmation, NoChangeConfirmed, ReconsiderationClosed,
        ReconsiderationEvent, ReconsiderationOpened,
    };
    use ideapot_kernel::sha2::{Digest, Sha256};
    use ideapot_wire::{WorkbenchActionWire, WorkbenchCommandWire, WorkbenchResultWire};

    const TOPIC: Uuid = Uuid::from_u128(0x58000);
    const MATERIAL: Uuid = Uuid::from_u128(0x58001);
    const OWNER_AGREE: Uuid = Uuid::from_u128(0x58010);
    const MEMBER_AGREE: Uuid = Uuid::from_u128(0x58011);
    const OWNER_AGAIN: Uuid = Uuid::from_u128(0x58012);
    const MEMBER_AGAIN: Uuid = Uuid::from_u128(0x58013);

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
            content_id: Uuid::from_u128(0x58020 + counter),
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
    fn is_reconsideration(recorded: &RecordedDomainEvent) -> bool {
        matches!(recorded.event, DomainEvent::Reconsideration(_))
    }
    fn statement(
        statement_id: Uuid,
        who: Uuid,
        topic_version: u64,
        reason: ContentRef,
    ) -> DomainEvent {
        DomainEvent::DecisionStatementRecorded(crate::DecisionStatementRecorded {
            schema_version: 1,
            statement_id,
            decision_id: decision_stream_id(TOPIC),
            topic_id: TOPIC,
            member: who,
            wording_version: 1,
            topic_version,
            position: crate::DecisionPosition::Agree,
            reason,
            audience: crate::StatementAudience::Holder,
        })
    }
    /// Hands a command the snapshot taken before a competing commit.
    struct PinnedWorkbench(WorkbenchSnapshot);
    #[async_trait]
    impl WorkbenchReadPort for PinnedWorkbench {
        async fn workbench_snapshot(
            &self,
            topic_id: Uuid,
        ) -> Result<Option<WorkbenchSnapshot>, PortError> {
            Ok((self.0.access.facts.topic_id == topic_id).then(|| self.0.clone()))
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
    /// The real cause, officialization and confirmation commands.
    struct Commands<'a> {
        p: &'a PersistencePorts,
        commit: &'a ObservedCommit,
        ids: &'a FakeId,
        clock: &'a FakeClock,
    }
    impl Commands<'_> {
        /// `who` revises the Topic members material from `version`.
        async fn revise(
            &self,
            reads: Arc<dyn WorkbenchReadPort>,
            who: Uuid,
            command: u128,
            version: u64,
        ) -> Result<WorkbenchResultWire, WorkbenchError> {
            crate::handle_workbench(
                crate::WorkbenchCommandPorts {
                    commit: self.commit,
                    reads,
                    access: self.p.access.clone(),
                    blobs: &crate::testkit::blob_memory::MemoryBlobStore::new(),
                    content_store: self.p.content.as_ref(),
                    extraction: &crate::testkit::extraction_stub::StubExtractionPort::new(),
                    ids: self.ids,
                    clock: self.clock,
                },
                &human(who),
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
        async fn officialize(
            &self,
            who: Uuid,
            command: u128,
            topic_version: u64,
        ) -> Result<OfficializationReceipt, WorkbenchError> {
            officialize_decision(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads: self.p.workbench.as_ref(),
                    ids: self.ids,
                    clock: self.clock,
                },
                &human(who),
                OfficializeDecisionRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    topic_version,
                    wording_version: 1,
                },
            )
            .await
        }
        async fn confirm(
            &self,
            reads: &dyn WorkbenchReadPort,
            who: Uuid,
            command: u128,
            topic_version: u64,
            reason: &str,
        ) -> Result<NoChangeReceipt, WorkbenchError> {
            confirm_no_change_needed(
                &TopicCommandPorts {
                    commit: self.commit,
                    reads,
                    ids: self.ids,
                    clock: self.clock,
                },
                &human(who),
                ConfirmNoChangeRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(command),
                    reconsideration: 1,
                    topic_version,
                    reason: reason.into(),
                },
            )
            .await
        }
    }
    /// Raw fixture at topic version 4 (account-backed principals only): the
    /// owner opens the topic, admits the member and relates both, registers
    /// the Topic members material M and proposes wording v1; both agree.
    async fn seed(p: &PersistencePorts, owner: Uuid, member: Uuid) {
        let decision = decision_stream_id(TOPIC);
        let mut seed = batch(
            owner,
            0x58050,
            &[
                (TOPIC, 0, 4),
                (MATERIAL, 0, 1),
                (decision, 0, 1),
                (OWNER_AGREE, 0, 1),
                (MEMBER_AGREE, 0, 1),
            ],
        );
        seed.content_writes = [
            "Reconsideration pilot",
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
                statement(OWNER_AGREE, owner, 4, reference(6)),
                statement(MEMBER_AGREE, member, 4, reference(6)),
            ],
        );
        p.commit
            .commit(seed)
            .await
            .expect("decision_reconsideration: seed");
    }
    /// Both related members agree again at `topic_version` on new streams.
    async fn restate(p: &PersistencePorts, owner: Uuid, member: Uuid, topic_version: u64) {
        let mut statements = batch(owner, 0x58060, &[(OWNER_AGAIN, 0, 1), (MEMBER_AGAIN, 0, 1)]);
        statements.content_writes = vec![ContentWrite {
            reference: reference(7),
            body: "Still agreed on the pilot".into(),
        }];
        officialization_events(
            &mut statements,
            vec![
                statement(OWNER_AGAIN, owner, topic_version, reference(7)),
                statement(MEMBER_AGAIN, member, topic_version, reference(7)),
            ],
        );
        p.commit
            .commit(statements)
            .await
            .expect("decision_reconsideration: restatement");
    }
    /// A fault at `stage` leaves nothing of `candidate`; the same batch then
    /// commits once and its retry returns the same receipt.
    async fn rolled_back(
        h: &impl PersistenceHarness,
        p: &PersistencePorts,
        candidate: &CommitBatch,
        stage: CommitStage,
    ) {
        let before = replay(p, "decision_reconsideration: rollback").await;
        h.fail_next_commit_at(stage).await;
        assert!(
            matches!(
                p.commit.commit(candidate.clone()).await,
                Err(PortError::Unavailable(_))
            ),
            "decision_reconsideration fault_{stage:?}"
        );
        assert_eq!(
            replay(p, "decision_reconsideration: rollback").await.events,
            before.events,
            "decision_reconsideration fault_{stage:?}: ledger rolls back"
        );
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
            "decision_reconsideration fault_{stage:?}: no receipt"
        );
        let receipt = p
            .commit
            .commit(candidate.clone())
            .await
            .expect("decision_reconsideration: recover");
        assert_eq!(
            p.commit
                .commit(candidate.clone())
                .await
                .expect("decision_reconsideration: retry"),
            receipt
        );
    }

    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let clock = Arc::new(FakeClock::new(58));
    let mut related = [owner, member];
    related.sort();
    let material_cause = |event_id: Uuid| crate::ChangeCause {
        kind: crate::ChangeCauseKind::MaterialRevised,
        target: crate::ChangeTarget::Material { id: MATERIAL },
        event_id,
    };
    let digest = |topic_version: u64, reason: &str| -> [u8; 32] {
        let mut hasher = Sha256::new();
        hasher.update(b"reconsideration-no-change-v1");
        hasher.update(TOPIC.as_bytes());
        hasher.update(1u64.to_be_bytes());
        hasher.update(topic_version.to_be_bytes());
        hasher.update((reason.len() as u64).to_be_bytes());
        hasher.update(reason.as_bytes());
        hasher.finalize().into()
    };
    let snapshot_of = |p: &PersistencePorts| {
        let workbench = p.workbench.clone();
        async move { workbench.workbench_snapshot(TOPIC).await.unwrap().unwrap() }
    };

    // Official version 1 at topic version 4.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x58100, 0x58100);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: clock.as_ref(),
    };
    assert_eq!(
        commands
            .officialize(member, 0x58030, 4)
            .await
            .expect("decision_reconsideration: officialize")
            .official_version,
        1
    );
    let first_official = p.reader.load_events(official).await.unwrap();
    assert_eq!(first_official.len(), 1);
    let official_event_id = first_official[0].header.event_id;
    let snapshot = snapshot_of(&p).await;
    let (_, state) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!(
        state.agreed,
        Some(AgreedOfficial {
            official_version: 1,
            official_event_id,
            agreed_topic_version: 4,
        })
    );
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &state),
        OfficialAgreementState::Current
    );

    // The owner revises M: the revision, the topic advance and the opening of
    // reconsideration 1 commit together; the batch declares the official
    // and empty execution streams beside the existing declarations.
    commands
        .revise(p.workbench.clone(), owner, 0x58031, 1)
        .await
        .expect("decision_reconsideration: first revision");
    let revised = observed.last();
    assert!(revised.topic_guard.is_none());
    assert_eq!(
        declarations(&revised),
        [
            (TOPIC, 4),
            (MATERIAL, 1),
            (decision, 1),
            (official, 1),
            (crate::execution_stream_id(TOPIC), 0),
        ]
        .into()
    );
    assert_eq!(revised.events.len(), 3);
    let revision_id = revised.events[0].header.event_id;
    assert!(matches!(
        &revised.events[0].event,
        DomainEvent::MaterialRevised(event) if event.material_id == MATERIAL && event.version == 2
    ));
    assert_eq!(
        revised.events[1].event,
        DomainEvent::TopicContextAdvanced(crate::TopicContextAdvanced {
            schema_version: 1,
            topic_id: TOPIC,
            material_id: Some(MATERIAL),
            material_version: Some(2),
            cause: Some(material_cause(revision_id)),
            advanced_by: owner,
        })
    );
    let first_opening = ReconsiderationOpened {
        reconsideration: 1,
        topic_id: TOPIC,
        decision_id: decision,
        official_version: 1,
        official_event_id,
        agreed_topic_version: 4,
        topic_version: 5,
        causes: vec![material_cause(revision_id)],
    };
    let opened = &revised.events[2];
    assert_eq!(
        opened.event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
            first_opening.clone()
        ))
    );
    assert_eq!(opened.header.stream_id, official);
    assert_eq!(opened.header.causation_id, revision_id);
    assert_eq!(opened.header.correlation_id, fixture_uuid(0x58031));
    assert_eq!(opened.header.actor, human(owner).actor);
    assert_eq!(opened.header.payload, canonicalize(&opened.event));
    assert_eq!(workbench_topic_of(&opened.event), Some(TOPIC));
    for (stream, recorded) in [MATERIAL, TOPIC, official].into_iter().zip(&revised.events) {
        assert_eq!(recorded.header.stream_id, stream);
        assert_eq!(
            p.reader.load_events(stream).await.unwrap().last(),
            Some(recorded),
            "decision_reconsideration: stored reaction round-trips"
        );
    }
    let stored = p.reader.load_events(official).await.unwrap();
    assert_eq!(stored.len(), 2);
    assert_eq!(stored[0], first_official[0]);
    let global = replay(&p, "decision_reconsideration: batch order").await;
    assert_eq!(
        global.events[global.events.len() - 3..]
            .iter()
            .map(|event| &event.recorded)
            .collect::<Vec<_>>(),
        revised.events.iter().collect::<Vec<_>>(),
        "decision_reconsideration: one batch in its own order"
    );
    let snapshot = snapshot_of(&p).await;
    assert_eq!(snapshot.access.facts.version, 5);
    assert_eq!(snapshot.events.last(), Some(opened));
    let (folded, state) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!((folded.version, folded.records.len()), (2, 1));
    assert_eq!(
        state
            .open()
            .map(|record| (record.opened_event_id, record.opened.clone())),
        Some((opened.header.event_id, first_opening.clone()))
    );
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &state),
        OfficialAgreementState::UnderReconsideration {
            reconsideration: 1,
            since_topic_version: 5,
        }
    );

    // Another cause while it is open: no reconsideration event, only the
    // official stream declaration.
    commands
        .revise(p.workbench.clone(), owner, 0x58032, 2)
        .await
        .expect("decision_reconsideration: second revision");
    let again = observed.last();
    assert!(again.topic_guard.is_none());
    assert_eq!(
        declarations(&again),
        [(TOPIC, 5), (MATERIAL, 2), (decision, 1), (official, 2)].into()
    );
    assert_eq!(again.events.len(), 2);
    assert!(!again.events.iter().any(is_reconsideration));
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);

    // The owner confirms at topic version 6: one confirmation, still open.
    let owner_reason = "  The log is mirrored elsewhere  ";
    let first = commands
        .confirm(p.workbench.as_ref(), owner, 0x58033, 6, owner_reason)
        .await
        .expect("decision_reconsideration: first confirmation");
    assert_eq!((first.reconsideration, first.closed), (1, false));
    assert!(!first.cursor.is_empty());
    let confirmed = observed.last();
    assert!(confirmed.topic_guard.is_none());
    assert_eq!(confirmed.expected_versions.len(), 2);
    assert_eq!(declarations(&confirmed), [(TOPIC, 6), (official, 2)].into());
    assert_eq!(confirmed.content_writes.len(), 1);
    let owner_reason_ref = confirmed.content_writes[0].reference.clone();
    assert_eq!(owner_reason_ref.version, 1);
    assert_eq!(
        confirmed.content_writes[0].body,
        "The log is mirrored elsewhere"
    );
    assert_eq!(
        confirmed.idempotency.key,
        IdempotencyKey {
            principal_id: owner,
            command_type: "ConfirmNoChangeNeeded".into(),
            scope_marker: TOPIC.to_string(),
            key: fixture_uuid(0x58033),
        }
    );
    assert_eq!(
        confirmed.idempotency.request_digest,
        digest(6, "The log is mirrored elsewhere")
    );
    assert_eq!(
        confirmed.idempotency.result_bytes,
        br#"{"reconsideration":1,"closed":false}"#
    );
    assert_eq!(confirmed.events.len(), 1);
    let owner_confirmation = &confirmed.events[0];
    assert_eq!(
        owner_confirmation.event,
        DomainEvent::Reconsideration(ReconsiderationEvent::NoChangeConfirmed(NoChangeConfirmed {
            reconsideration: 1,
            topic_id: TOPIC,
            topic_version: 6,
            member: owner,
            reason: owner_reason_ref.clone(),
        }))
    );
    assert_eq!(owner_confirmation.header.stream_id, official);
    assert_eq!(
        owner_confirmation.header.causation_id,
        fixture_uuid(0x58033)
    );
    assert_eq!(
        owner_confirmation.header.correlation_id,
        fixture_uuid(0x58033)
    );
    assert_eq!(owner_confirmation.header.actor, human(owner).actor);
    assert_eq!(
        owner_confirmation.header.payload,
        canonicalize(&owner_confirmation.event)
    );
    assert_eq!(workbench_topic_of(&owner_confirmation.event), Some(TOPIC));
    assert_eq!(
        p.content.get(&owner_reason_ref).await.unwrap().as_deref(),
        Some("The log is mirrored elsewhere")
    );
    assert_eq!(
        p.reader.load_events(official).await.unwrap().last(),
        Some(owner_confirmation)
    );

    // The member's confirmation closes it in the same batch, naming every
    // related member's counted confirmation in related-set order.
    let second = commands
        .confirm(
            p.workbench.as_ref(),
            member,
            0x58034,
            6,
            "Nothing in the decision moved",
        )
        .await
        .expect("decision_reconsideration: closing confirmation");
    assert_eq!((second.reconsideration, second.closed), (1, true));
    let closing = observed.last();
    assert!(closing.topic_guard.is_none());
    assert_eq!(declarations(&closing), [(TOPIC, 6), (official, 3)].into());
    assert_eq!(
        closing.idempotency.result_bytes,
        br#"{"reconsideration":1,"closed":true}"#
    );
    assert_eq!(closing.events.len(), 2);
    let member_confirmation = &closing.events[0];
    assert!(matches!(
        &member_confirmation.event,
        DomainEvent::Reconsideration(ReconsiderationEvent::NoChangeConfirmed(event))
            if event.member == member && event.topic_version == 6 && event.reconsideration == 1
    ));
    let first_closure = ReconsiderationClosed {
        reconsideration: 1,
        topic_id: TOPIC,
        topic_version: 6,
        confirmations: related
            .iter()
            .map(|who| NoChangeConfirmation {
                member: *who,
                confirmation_id: if *who == owner {
                    owner_confirmation.header.event_id
                } else {
                    member_confirmation.header.event_id
                },
            })
            .collect(),
    };
    assert_eq!(
        closing.events[1].event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationClosed(
            first_closure.clone()
        ))
    );
    for recorded in &closing.events {
        assert_eq!(recorded.header.stream_id, official);
        assert_eq!(recorded.header.causation_id, fixture_uuid(0x58034));
        assert_eq!(recorded.header.correlation_id, fixture_uuid(0x58034));
        assert_eq!(recorded.header.actor, human(member).actor);
        assert_eq!(recorded.header.payload, canonicalize(&recorded.event));
        assert_eq!(workbench_topic_of(&recorded.event), Some(TOPIC));
    }
    let stored = p.reader.load_events(official).await.unwrap();
    assert_eq!(stored.len(), 5);
    assert_eq!(stored[3..], closing.events[..]);
    let snapshot = snapshot_of(&p).await;
    let (folded, state) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!(folded.version, 5);
    assert!(state.open().is_none());
    assert_eq!(
        state.reconsiderations[0].closure,
        Some(Closure::NoChangeNeeded {
            event_id: closing.events[1].header.event_id,
            closed: first_closure,
        })
    );
    assert_eq!(
        state.agreed,
        Some(AgreedOfficial {
            official_version: 1,
            official_event_id,
            agreed_topic_version: 6,
        })
    );
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &state),
        OfficialAgreementState::Current
    );

    // A new cause opens reconsideration 2 from the closed topic version.
    commands
        .revise(p.workbench.clone(), owner, 0x58035, 3)
        .await
        .expect("decision_reconsideration: third revision");
    let reopened = observed.last();
    assert_eq!(
        declarations(&reopened),
        [
            (TOPIC, 6),
            (MATERIAL, 3),
            (decision, 1),
            (official, 5),
            (crate::execution_stream_id(TOPIC), 0),
        ]
        .into()
    );
    assert_eq!(reopened.events.len(), 3);
    let reopening_id = reopened.events[0].header.event_id;
    assert_eq!(
        reopened.events[2].event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
            ReconsiderationOpened {
                reconsideration: 2,
                topic_id: TOPIC,
                decision_id: decision,
                official_version: 1,
                official_event_id,
                agreed_topic_version: 6,
                topic_version: 7,
                causes: vec![material_cause(reopening_id)],
            }
        ))
    );
    assert_eq!(reopened.events[2].header.causation_id, reopening_id);
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 6);

    // Both agree again at topic version 7 and the owner officializes version
    // 2: one `DecisionOfficialized`, declared at the official stream version,
    // closes reconsideration 2 by fold.
    restate(&p, owner, member, 7).await;
    assert_eq!(
        commands
            .officialize(owner, 0x58036, 7)
            .await
            .expect("decision_reconsideration: officialize again")
            .official_version,
        2
    );
    let reofficialized = observed.last();
    assert_eq!(reofficialized.events.len(), 1);
    assert!(matches!(
        &reofficialized.events[0].event,
        DomainEvent::DecisionOfficialized(event)
            if event.official_version == 2 && event.topic_version == 7
    ));
    assert_eq!(declarations(&reofficialized)[&official], 6);
    let second_official_id = reofficialized.events[0].header.event_id;
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 7);
    let snapshot = snapshot_of(&p).await;
    let (folded, state) = fold_reconsiderations(&snapshot).unwrap();
    assert_eq!((folded.version, folded.records.len()), (7, 2));
    assert_eq!(state.reconsiderations.len(), 2);
    assert_eq!(
        state.reconsiderations[1].closure,
        Some(Closure::Reofficialized {
            official_version: 2,
            event_id: second_official_id,
        })
    );
    assert_eq!(
        state.agreed,
        Some(AgreedOfficial {
            official_version: 2,
            official_event_id: second_official_id,
            agreed_topic_version: 7,
        })
    );
    assert_eq!(
        official_agreement_state(&snapshot.access.facts, &state),
        OfficialAgreementState::Current
    );
    let service = OfficialContentService::new(
        p.workbench.clone(),
        p.access.clone(),
        p.content.clone(),
        clock.clone(),
    );
    let (content, _) = service.official_content(owner, TOPIC).await.unwrap();
    assert_eq!(content.agreement, OfficialAgreementState::Current);
    assert_eq!(
        content
            .records
            .iter()
            .map(|record| (record.official_version, record.closed_reconsideration))
            .collect::<Vec<_>>(),
        [(2, Some(2)), (1, None)]
    );
    assert_eq!(
        content
            .reconsiderations
            .iter()
            .map(|view| (view.number, view.status.clone()))
            .collect::<Vec<_>>(),
        [
            (
                2,
                ReconsiderationStatus::Reofficialized {
                    official_version: 2,
                    topic_version: 7,
                    at_micros: reofficialized.events[0].header.recorded_at,
                }
            ),
            (
                1,
                ReconsiderationStatus::NoChangeNeeded {
                    topic_version: 6,
                    at_micros: closing.events[1].header.recorded_at,
                }
            ),
        ]
    );
    assert_eq!(
        content
            .reconsiderations
            .iter()
            .map(|view| view
                .causes
                .iter()
                .map(|cause| (cause.topic_version, cause.opened))
                .collect::<Vec<_>>())
            .collect::<Vec<_>>(),
        [vec![(7, true)], vec![(5, true), (6, false)]]
    );
    assert_eq!(
        content.reconsiderations[1]
            .confirmations
            .iter()
            .map(|confirmation| (
                confirmation.member_id,
                confirmation.confirmation_id,
                confirmation.reason.as_str(),
                confirmation.counts
            ))
            .collect::<BTreeSet<_>>(),
        [
            (
                owner,
                owner_confirmation.header.event_id,
                "The log is mirrored elsewhere",
                true
            ),
            (
                member,
                member_confirmation.header.event_id,
                "Nothing in the decision moved",
                true
            ),
        ]
        .into()
    );

    // The owner's first command replays its receipt without a commit; the
    // same command id with another topic version conflicts.
    let batches = observed.count();
    let ledger = replay(&p, "decision_reconsideration: replay").await;
    assert_eq!(
        commands
            .confirm(p.workbench.as_ref(), owner, 0x58033, 6, owner_reason)
            .await,
        Ok(first.clone()),
        "decision_reconsideration: the same command replays its receipt"
    );
    assert_eq!(
        commands
            .confirm(p.workbench.as_ref(), owner, 0x58033, 7, owner_reason)
            .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(
        replay(&p, "decision_reconsideration: replay").await.events,
        ledger.events
    );
    ledger.validate_gap_free().unwrap();

    // A cause judged on a snapshot without an official record, then an
    // officialization commits: the cause's official stream declaration (0)
    // conflicts and nothing is written; judged again it opens.
    let p = h.fresh().await;
    seed(&p, owner, member).await;
    let ids = FakeId::new(0x58200, 0x58200);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = Commands {
        p: &p,
        commit: &observed,
        ids: &ids,
        clock: clock.as_ref(),
    };
    let pinned: Arc<dyn WorkbenchReadPort> = Arc::new(PinnedWorkbench(snapshot_of(&p).await));
    commands
        .officialize(member, 0x58040, 4)
        .await
        .expect("decision_reconsideration: competing officialization");
    let before = replay(&p, "decision_reconsideration: reaction conflict").await;
    assert_eq!(
        commands.revise(pinned, owner, 0x58041, 1).await,
        Err(WorkbenchError::Conflict)
    );
    let failed = observed.last();
    assert_eq!(declarations(&failed)[&official], 0);
    assert!(!failed.events.iter().any(is_reconsideration));
    assert_eq!(
        replay(&p, "decision_reconsideration: reaction conflict")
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
    commands
        .revise(p.workbench.clone(), owner, 0x58041, 1)
        .await
        .expect("decision_reconsideration: cause judged again");
    let retried = observed.last();
    assert_eq!(declarations(&retried)[&official], 1);
    assert!(matches!(
        &retried.events[2].event,
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(event))
            if event.reconsideration == 1 && event.agreed_topic_version == 4 && event.topic_version == 5
    ));
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);

    // A confirmation judged before another one commits conflicts on the
    // official stream; judged again it closes.
    let pinned = PinnedWorkbench(snapshot_of(&p).await);
    commands
        .confirm(
            p.workbench.as_ref(),
            member,
            0x58042,
            5,
            "No change for the member",
        )
        .await
        .expect("decision_reconsideration: competing confirmation");
    let before = replay(&p, "decision_reconsideration: confirmation conflict").await;
    assert_eq!(
        commands
            .confirm(&pinned, owner, 0x58043, 5, "No change for the owner")
            .await,
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(declarations(&observed.last())[&official], 2);
    assert_eq!(
        replay(&p, "decision_reconsideration: confirmation conflict")
            .await
            .events,
        before.events
    );
    let closed = commands
        .confirm(
            p.workbench.as_ref(),
            owner,
            0x58043,
            5,
            "No change for the owner",
        )
        .await
        .expect("decision_reconsideration: confirmation judged again");
    assert_eq!((closed.reconsideration, closed.closed), (1, true));
    assert_eq!(p.reader.load_events(official).await.unwrap().len(), 5);

    // Every fault rolls back the whole cause batch (three streams) and the
    // whole confirmation batch, content and receipt included.
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let p = h.fresh().await;
        seed(&p, owner, member).await;
        let ids = FakeId::new(0x58300, 0x58300);
        let live = ObservedCommit::new(p.commit.clone(), false);
        Commands {
            p: &p,
            commit: &live,
            ids: &ids,
            clock: clock.as_ref(),
        }
        .officialize(member, 0x58044, 4)
        .await
        .expect("decision_reconsideration: fault fixture");
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let capturing = Commands {
            p: &p,
            commit: &capture,
            ids: &ids,
            clock: clock.as_ref(),
        };
        assert_eq!(
            capturing
                .revise(p.workbench.clone(), owner, 0x58045, 1)
                .await,
            Err(WorkbenchError::Unavailable)
        );
        let cause = capture.last();
        assert_eq!(cause.events.len(), 3);
        assert!(is_reconsideration(&cause.events[2]));
        rolled_back(h, &p, &cause, stage).await;
        assert_eq!(p.reader.load_events(official).await.unwrap().len(), 2);
        assert_eq!(
            capturing
                .confirm(p.workbench.as_ref(), owner, 0x58046, 5, "No change")
                .await,
            Err(WorkbenchError::Unavailable)
        );
        let confirmation = capture.last();
        assert_eq!(confirmation.events.len(), 1);
        rolled_back(h, &p, &confirmation, stage).await;
        assert_eq!(p.reader.load_events(official).await.unwrap().len(), 3);
        replay(&p, "decision_reconsideration: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
    transcript.push_str(
        "decision_reconsideration: opened_same_batch attributed already_open joint_closure reopened reofficialized replay reaction_conflict confirmation_conflict rollback\n",
    );
}
