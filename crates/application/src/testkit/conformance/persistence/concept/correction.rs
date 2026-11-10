// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Epic 7 entry 7: what a meaning correction reaches. A correction whose
//! active links reach the current decision wording, the current official
//! record or a claim of a premise chain commits, in the one batch, its own
//! event, the `ConceptCorrected` context advance and the reconsideration
//! reaction (the opening and the judgment request of an irreversible
//! execution) caused by the correction's event; a correction that reaches
//! nothing there writes the concept stream alone. The same facts, declared
//! streams, conflicts, rollbacks, replays and reads on every backend.
use super::*;
use crate::{
    execution_stream_id, register_execution, ChangeCause, ChangeCauseKind, ChangeTarget,
    ExecutionEvent, ImpactReviewService, ReconsiderationEvent, RegisterExecutionRequest,
    Reversibility, TopicWorkbenchService,
};
use ideapot_wire::{
    ClaimReviewNeedWire, CorrectionDecisionWire, CorrectionImpactWire, ImpactCauseKindWire,
    ImpactClaimRoleWire, ImpactReconsiderationWire,
};

const NEW_TEXT: &str = "A paying organisation";
const NEW_REASON: &str = "Billing is per customer";
const CORRECTED_BY: u128 = 0x8B200;

fn event_kind(recorded: &RecordedDomainEvent) -> &'static str {
    match &recorded.event {
        DomainEvent::Concept(ConceptEvent::MeaningCorrected(_)) => "MeaningCorrected",
        DomainEvent::TopicContextAdvanced(_) => "TopicContextAdvanced",
        DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(_)) => {
            "ReconsiderationOpened"
        }
        DomainEvent::Execution(ExecutionEvent::JudgmentRequested(_)) => "JudgmentRequested",
        _ => "other",
    }
}

type Boxed<'a, T> = std::pin::Pin<Box<dyn std::future::Future<Output = T> + Send + 'a>>;

/// S-09 as `viewer` reads it. The read's future is large; boxing it keeps the
/// scenario's own frame small (a debug build overflows a test thread's stack).
fn impact_read<'a>(
    commands: &'a Commands<'a>,
    viewer: Uuid,
    clock: &'a Arc<FakeClock>,
) -> Boxed<'a, ideapot_wire::ImpactReviewWire> {
    Box::pin(async move {
        ImpactReviewService::new(
            Arc::new(commands.named(None)),
            commands.p.access.clone(),
            commands.p.content.clone(),
            clock.clone(),
        )
        .read_reflected(viewer, TOPIC)
        .await
        .expect("concept correction: impact read")
        .0
    })
}

/// S-02 as `viewer` reads it, boxed for the same reason.
fn workbench_read<'a>(
    commands: &'a Commands<'a>,
    viewer: Uuid,
    clock: &'a Arc<FakeClock>,
) -> Boxed<'a, ideapot_wire::TopicWorkbenchWire> {
    Box::pin(async move {
        TopicWorkbenchService::new(
            Arc::new(commands.named(None)),
            commands.p.access.clone(),
            commands.p.content.clone(),
            clock.clone(),
        )
        .read(viewer, TOPIC)
        .await
        .expect("concept correction: workbench read")
    })
}

async fn stream_len(p: &PersistencePorts, stream: Uuid) -> u64 {
    p.reader.load_events(stream).await.unwrap().len() as u64
}

async fn total_events(p: &PersistencePorts) -> usize {
    replay(p, "concept correction").await.events.len()
}

/// An irreversible execution of official v1 assigned to the owner.
async fn register(commands: &Commands<'_>, ids: &FakeId, command: u128) {
    let reads = commands.named(None);
    register_execution(
        &TopicCommandPorts {
            commit: commands.commit,
            reads: &reads,
            ids,
            clock: commands.clock.as_ref(),
        },
        &human(commands.owner),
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
    .expect("concept correction: execution registered");
}

/// Links meaning `end` of the owner to the target `kind` (a claim by its
/// text).
async fn link(
    commands: &Commands<'_>,
    command: u128,
    end: MeaningEndWire,
    kind: LinkTargetKindWire,
    text: Option<&str>,
) {
    let read = commands.read(commands.owner, TOPIC).await.unwrap();
    let target = target_of(&read, kind, text);
    commands
        .link(
            plain(commands.owner, command, &Choice::none()),
            end,
            target,
            "",
        )
        .await
        .expect("concept correction: link");
}

/// The meaning's correction impact of `version`.
async fn impact_of(
    commands: &Commands<'_>,
    viewer: Uuid,
    (concept, meaning, version): (u64, u64, u64),
) -> CorrectionImpactWire {
    let read = commands.read(viewer, TOPIC).await.unwrap();
    let record = read
        .concepts
        .iter()
        .find(|row| row.concept == concept)
        .and_then(|row| row.meanings.iter().find(|row| row.meaning == meaning))
        .expect("concept correction: the meaning");
    std::iter::once(&record.current)
        .chain(&record.previous)
        .find(|row| row.version == version)
        .and_then(|row| row.correction_impact.clone())
        .expect("concept correction: the correction impact")
}

/// A fresh store: the seeded topic (decision wording v1 with premise
/// claim A, official v1, claim B outside the premise chain), the other
/// topic, the owner's concept 1 and the member's concept 2.
struct Store {
    p: PersistencePorts,
}

async fn world(h: &impl PersistenceHarness, owner: Uuid, member: Uuid) -> Store {
    let p = h.fresh().await;
    seed_relations_with(&p, owner, member, Some(vec![CLAIM_A])).await;
    seed_other(&p, owner).await;
    Store { p }
}

impl Store {
    /// The commands over this store.
    fn commands<'a>(
        &'a self,
        commit: &'a ObservedCommit,
        ids: &'a FakeId,
        clock: &'a Arc<FakeClock>,
        (owner, member): (Uuid, Uuid),
    ) -> Commands<'a> {
        Commands {
            p: &self.p,
            commit,
            ids,
            clock,
            owner,
            member,
        }
    }
}

async fn concepts(commands: &Commands<'_>, base: u128) {
    let none = Choice::none();
    commands
        .create(
            None,
            commands.owner,
            base,
            ("Account", "A billing entity"),
            &none,
        )
        .await
        .expect("concept correction: concept 1");
    commands
        .create(
            None,
            commands.member,
            base + 1,
            ("Order", "A purchase"),
            &none,
        )
        .await
        .expect("concept correction: concept 2");
}

pub(in super::super) async fn concept_correction(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    transcript: &mut String,
) {
    let clock = Arc::new(FakeClock::new(NOW_MILLIS));
    // Each phase is its own boxed future: a debug build gives one large
    // scenario a poll frame too big for a test thread's stack.
    Box::pin(reaction_phase(h, owner, member, &clock)).await;
    Box::pin(silent_phase(h, owner, member, &clock)).await;
    Box::pin(competition_phase(h, owner, member, &clock)).await;
    Box::pin(rollback_phase(h, owner, member, &clock)).await;
    Box::pin(membership_phase(h, owner, member, &clock)).await;
    transcript.push_str(
        "concept_correction: reaction_batch causation_event_id declared_chain_streams replay_original digest_conflict reads_derive_same_reach join_open_reconsideration silent_concept_stream_only linked_meaning_declares_decision_streams stale_claim_review competitor_conflicts rollback_all_stages removed_member_replay isolated_other_topic\n",
    );
}

/// The reacting correction, its replay, the reads and the joined opening.
async fn reaction_phase(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    clock: &Arc<FakeClock>,
) {
    let stream = concept_stream_id(TOPIC);
    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let execution = execution_stream_id(TOPIC);
    let store = world(h, owner, member).await;
    let p = &store.p;
    let ids = FakeId::new(0x8B100, 0x8B100);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = store.commands(&observed, &ids, clock, (owner, member));
    commands.statement(member, 0x8B001).await;
    concepts(&commands, 0x8B010).await;
    register(&commands, &ids, 0x8B020).await;
    link(
        &commands,
        0x8B030,
        end(1, 1, 1),
        LinkTargetKindWire::Claim,
        Some(CLAIM_A_BODY),
    )
    .await;
    link(
        &commands,
        0x8B031,
        end(1, 1, 1),
        LinkTargetKindWire::Statement,
        None,
    )
    .await;
    link(
        &commands,
        0x8B032,
        end(2, 2, 1),
        LinkTargetKindWire::Decision,
        None,
    )
    .await;

    let topic_before = commands.snapshot().await.access.facts.version;
    let judged: Vec<(Uuid, u64)> = {
        let mut judged = Vec::new();
        for stream in [stream, decision, CLAIM_A, official, execution] {
            judged.push((stream, stream_len(p, stream).await));
        }
        judged
    };
    let others = stream_len(p, OTHER_TOPIC).await;
    let none = Choice::none();
    let receipt = commands
        .correct(
            None,
            member,
            CORRECTED_BY,
            (1, 1, 1),
            (NEW_TEXT, NEW_REASON),
            &none,
        )
        .await
        .expect("concept correction: reacting correction");
    assert_eq!(numbers(&receipt), (1, 1, 2));
    let batch = observed.last();
    assert_eq!(
        batch.events.iter().map(event_kind).collect::<Vec<_>>(),
        [
            "MeaningCorrected",
            "TopicContextAdvanced",
            "ReconsiderationOpened",
            "JudgmentRequested"
        ],
        "concept correction: one atomic batch in order"
    );
    assert_eq!(
        batch
            .events
            .iter()
            .map(|recorded| recorded.header.stream_id)
            .collect::<Vec<_>>(),
        [stream, TOPIC, official, execution]
    );
    let source = batch.events[0].header.event_id;
    assert_eq!(
        batch.events[0].header.causation_id,
        fixture_uuid(CORRECTED_BY)
    );
    for recorded in &batch.events {
        assert_eq!(recorded.header.correlation_id, fixture_uuid(CORRECTED_BY));
        assert_eq!(recorded.header.actor.id, member.to_string());
        assert_eq!(
            recorded.header.payload,
            crate::canonicalize(&recorded.event)
        );
    }
    for recorded in &batch.events[1..] {
        assert_eq!(
            recorded.header.causation_id, source,
            "concept correction: caused by the correction event"
        );
    }
    let cause = ChangeCause {
        kind: ChangeCauseKind::ConceptCorrected,
        target: ChangeTarget::ConceptMeaning {
            concept: 1,
            meaning: 1,
        },
        event_id: source,
    };
    let DomainEvent::TopicContextAdvanced(advanced) = &batch.events[1].event else {
        panic!("concept correction: advance")
    };
    assert_eq!(advanced.cause, Some(cause.clone()));
    let DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(opened)) =
        &batch.events[2].event
    else {
        panic!("concept correction: opening")
    };
    assert_eq!(opened.causes, [cause]);
    assert_eq!(opened.topic_version, topic_before + 1);
    let declared = declarations(&batch);
    assert_eq!(declared.get(&TOPIC), Some(&topic_before));
    for (judged_stream, version) in &judged {
        assert_eq!(
            declared.get(judged_stream),
            Some(version),
            "{judged_stream}"
        );
    }
    assert!(
        !declared.contains_key(&CLAIM_B),
        "outside the premise chain"
    );
    assert!(batch.topic_guard.is_none());
    assert_eq!(written(&batch).len(), 2);
    // The request digest and the receipt are the 7.5 ones: the reaction is
    // not an input of the command.
    assert_eq!(
        batch.idempotency.request_digest,
        correct_digest((1, 1, 1), NEW_TEXT, NEW_REASON, 0, &[]),
        "concept correction: independent oracle digest"
    );
    assert_eq!(
        batch.idempotency.key,
        key(member, "CorrectMeaning", CORRECTED_BY)
    );
    assert_eq!(
        std::str::from_utf8(&batch.idempotency.result_bytes).unwrap(),
        r#"{"concept":1,"meaning":1,"version":2}"#
    );
    assert_eq!(stream_len(p, TOPIC).await, topic_before + 1);
    assert_eq!(stream_len(p, OTHER_TOPIC).await, others, "another topic");

    // The same request is the original receipt and writes nothing; another
    // request under the same key is a conflict.
    let batches = observed.count();
    let events = total_events(p).await;
    assert_eq!(
        commands
            .correct(
                None,
                member,
                CORRECTED_BY,
                (1, 1, 1),
                (NEW_TEXT, NEW_REASON),
                &none,
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Ok((1, 1, 2))
    );
    assert_eq!(
        commands
            .correct(
                None,
                member,
                CORRECTED_BY,
                (1, 1, 1),
                (NEW_TEXT, "Another reason"),
                &none,
            )
            .await
            .map(|receipt| numbers(&receipt)),
        Err(WorkbenchError::Conflict)
    );
    assert_eq!(observed.count(), batches);
    assert_eq!(total_events(p).await, events);

    Box::pin(reaction_reads(
        &commands,
        (owner, member),
        clock,
        topic_before,
    ))
    .await;
    Box::pin(reaction_join(&commands, &observed, owner, clock)).await;
}

/// S-06, S-09 and S-02 derive the same reach from the ledger; the reads
/// write nothing.
async fn reaction_reads(
    commands: &Commands<'_>,
    (owner, member): (Uuid, Uuid),
    clock: &Arc<FakeClock>,
    topic_before: u64,
) {
    let p = commands.p;
    let events = total_events(p).await;
    let anchor = format!("impact-change-v{}", topic_before + 1);
    let mut reaches = Vec::new();
    for viewer in [owner, member] {
        reaches.push(impact_of(commands, viewer, (1, 1, 2)).await);
    }
    assert_eq!(reaches[0], reaches[1], "shared topic content");
    assert_eq!(reaches[0].decision, CorrectionDecisionWire::Reached);
    assert_eq!(reaches[0].claims.len(), 1);
    assert_eq!(reaches[0].claims[0].text, CLAIM_A_BODY);
    assert_eq!(reaches[0].statements.len(), 1);
    assert_eq!(
        reaches[0].reconsideration,
        Some(ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: true
        })
    );
    assert_eq!(reaches[0].change_anchor.as_deref(), Some(anchor.as_str()));
    assert!(!contains_uuid(&serde_json::to_string(&reaches[0]).unwrap()));
    let impact = impact_read(commands, owner, clock).await;
    let row = impact
        .changes
        .iter()
        .find(|change| change.topic_version == topic_before + 1)
        .expect("concept correction: the S-09 row");
    assert_eq!(row.kinds, [ImpactCauseKindWire::ConceptCorrected]);
    assert_eq!(
        row.causes,
        ["Concept 1, meaning 1 was corrected from v1 to v2."]
    );
    assert_eq!(row.changed_by.as_deref(), Some(MEMBER_HANDLE));
    assert_eq!(row.claims.len(), 1);
    assert_eq!(
        row.claims[0].role,
        ImpactClaimRoleWire::LinkedToCorrectedMeaning
    );
    assert!(row
        .decision
        .as_ref()
        .is_some_and(|decision| decision.determined));
    assert!(row
        .official
        .as_ref()
        .is_some_and(|official| official.determined));
    assert_eq!(row.executions.len(), 1);
    assert!(row.executions[0].judgment_request.is_some());
    let s02 = workbench_read(commands, owner, clock).await;
    let claim_a = s02
        .claims
        .iter()
        .find(|claim| claim.body == CLAIM_A_BODY)
        .unwrap();
    assert_eq!(
        s02.claim_review_need(claim_a),
        Some(ClaimReviewNeedWire::LinkedMeaningCorrected)
    );
    let claim_b = s02
        .claims
        .iter()
        .find(|claim| claim.body == CLAIM_B_BODY)
        .unwrap();
    assert_eq!(s02.claim_review_need(claim_b), None);
    assert_eq!(total_events(p).await, events, "the reads wrote nothing");
}

/// The open reconsideration is joined, never opened twice.
async fn reaction_join(
    commands: &Commands<'_>,
    observed: &ObservedCommit,
    owner: Uuid,
    _clock: &Arc<FakeClock>,
) {
    let p = commands.p;
    let none = Choice::none();
    let before = total_events(p).await;
    commands
        .correct(
            None,
            owner,
            CORRECTED_BY + 1,
            (2, 2, 1),
            ("A purchase order", "Clearer"),
            &none,
        )
        .await
        .expect("concept correction: joining correction");
    let joined = observed.last();
    assert_eq!(
        joined.events.iter().map(event_kind).collect::<Vec<_>>(),
        ["MeaningCorrected", "TopicContextAdvanced"]
    );
    assert_eq!(total_events(p).await, before + 2);
    assert_eq!(
        impact_of(commands, owner, (2, 2, 2)).await.reconsideration,
        Some(ImpactReconsiderationWire {
            reconsideration: 1,
            opened_by_this_change: false
        })
    );
}

/// Corrections that reach nothing in the decision context write the
/// concept stream alone.
async fn silent_phase(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    clock: &Arc<FakeClock>,
) {
    let stream = concept_stream_id(TOPIC);
    let decision = decision_stream_id(TOPIC);
    let official = official_stream_id(TOPIC);
    let store = world(h, owner, member).await;
    let p = &store.p;
    let ids = FakeId::new(0x8B300, 0x8B300);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = store.commands(&observed, &ids, clock, (owner, member));
    commands.statement(member, 0x8B301).await;
    concepts(&commands, 0x8B310).await;
    let none = Choice::none();
    // A claim outside every premise chain: declared, never reacted to.
    link(
        &commands,
        0x8B320,
        end(1, 1, 1),
        LinkTargetKindWire::Claim,
        Some(CLAIM_B_BODY),
    )
    .await;
    let topic = stream_len(p, TOPIC).await;
    let events = total_events(p).await;
    commands
        .correct(
            None,
            member,
            0x8B330,
            (1, 1, 1),
            (NEW_TEXT, NEW_REASON),
            &none,
        )
        .await
        .expect("concept correction: silent correction");
    let batch = observed.last();
    assert_eq!(
        batch.events.iter().map(event_kind).collect::<Vec<_>>(),
        ["MeaningCorrected"]
    );
    assert_eq!(total_events(p).await, events + 1);
    assert_eq!(stream_len(p, TOPIC).await, topic, "the topic is untouched");
    let declared = declarations(&batch);
    for judged in [decision, official, CLAIM_A] {
        assert!(
            declared.contains_key(&judged),
            "a linked claim declares {judged}"
        );
    }
    assert!(declared.contains_key(&stream));
    let impact = impact_of(&commands, owner, (1, 1, 2)).await;
    assert_eq!(impact.decision, CorrectionDecisionWire::NotReached);
    assert!(impact.reconsideration.is_none() && impact.change_anchor.is_none());
    let s02 = workbench_read(&commands, owner, clock).await;
    let claim_b = s02
        .claims
        .iter()
        .find(|claim| claim.body == CLAIM_B_BODY)
        .unwrap();
    assert_eq!(
        s02.claim_review_need(claim_b),
        Some(ClaimReviewNeedWire::LinkedMeaningCorrected)
    );
    // The claim is reviewed: the need clears, the correction stays.
    review_claim(p, owner, 0x8A1A0, CLAIM_B, 1).await;
    let s02 = workbench_read(&commands, owner, clock).await;
    let claim_b = s02
        .claims
        .iter()
        .find(|claim| claim.body == CLAIM_B_BODY)
        .unwrap();
    assert_eq!(s02.claim_review_need(claim_b), None);
    assert_eq!(impact_of(&commands, owner, (1, 1, 2)).await.claims.len(), 1);

    // A statement alone reaches no claim, wording or official record: it
    // writes the concept stream alone, yet a linked meaning always declares
    // the decision, premise-chain claim and official streams (the approved
    // default), never a topic-wide guard.
    link(
        &commands,
        0x8B340,
        end(2, 2, 1),
        LinkTargetKindWire::Statement,
        None,
    )
    .await;
    commands
        .correct(
            None,
            owner,
            0x8B350,
            (2, 2, 1),
            ("A purchase order", "Clearer"),
            &none,
        )
        .await
        .expect("concept correction: statement-only correction");
    let batch = observed.last();
    assert_eq!(
        batch.events.iter().map(event_kind).collect::<Vec<_>>(),
        ["MeaningCorrected"]
    );
    let declared = declarations(&batch);
    assert_eq!(
        declared.keys().copied().collect::<BTreeSet<_>>(),
        BTreeSet::from([TOPIC, stream, decision, official, CLAIM_A]),
        "the decision context's streams are declared"
    );
    assert!(batch.topic_guard.is_none());
}

/// Everything the reaction judged that moves before the commit conflicts
/// and leaves nothing of the correction.
async fn competition_phase(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    clock: &Arc<FakeClock>,
) {
    let decision = decision_stream_id(TOPIC);
    let none = Choice::none();
    for race in 0..4u128 {
        let store = world(h, owner, member).await;
        let p = &store.p;
        let seed = 0x8B500 + race as u64 * 0x100;
        let ids = FakeId::new(seed, seed);
        let observed = ObservedCommit::new(p.commit.clone(), false);
        let commands = store.commands(&observed, &ids, clock, (owner, member));
        commands.statement(member, 0x8B501 + race * 0x100).await;
        concepts(&commands, 0x8B510 + race * 0x100).await;
        register(&commands, &ids, 0x8B520 + race * 0x100).await;
        link(
            &commands,
            0x8B530 + race * 0x100,
            end(1, 1, 1),
            LinkTargetKindWire::Claim,
            Some(CLAIM_A_BODY),
        )
        .await;
        let pinned = commands.snapshot().await;
        match race {
            // A claim of the premise chain is reviewed.
            0 => review_claim(p, owner, 0x8A1A1, CLAIM_A, 1).await,
            // Another member records on the concept stream.
            1 => {
                commands
                    .create(None, member, 0x8B540, ("Other", "Something"), &none)
                    .await
                    .expect("concept correction: competing concept");
            }
            // Another execution registers.
            2 => register(&commands, &ids, 0x8B541).await,
            // The decision wording is revised.
            _ => {
                let mut revised = batch(owner, 0x8B542, &[(decision, 1, 1)]);
                revised.content_writes = vec![
                    ContentWrite {
                        reference: reference(0x90),
                        body: "Pilot with three teams".into(),
                    },
                    ContentWrite {
                        reference: reference(0x91),
                        body: "Two teams signed up".into(),
                    },
                ];
                officialization_events(
                    &mut revised,
                    vec![DomainEvent::DecisionRevised(crate::DecisionRevised {
                        schema_version: 1,
                        decision_id: decision,
                        topic_id: TOPIC,
                        topic_version: 3,
                        wording_version: 2,
                        wording: reference(0x90),
                        conditions: None,
                        uncertainty: None,
                        reason: reference(0x91),
                        revised_by: owner,
                        premises: Some(vec![CLAIM_A]),
                    })],
                );
                p.commit
                    .commit(revised)
                    .await
                    .expect("concept correction: competing revision");
            }
        }
        let events = total_events(p).await;
        let batches = observed.count();
        // The reaction was judged on the snapshot taken before the competitor.
        let pinned_correct = {
            let reads = commands.named(Some(pinned));
            correct_meaning(
                &commands.ports(&reads),
                &human(member),
                CorrectMeaningRequest {
                    topic_id: TOPIC,
                    command_id: fixture_uuid(0x8B550 + race),
                    concept: 1,
                    meaning: 1,
                    version: 1,
                    text: NEW_TEXT.into(),
                    reason: NEW_REASON.into(),
                    candidate_snapshot: 0,
                    sources: Vec::new(),
                },
            )
            .await
        };
        assert_eq!(
            pinned_correct.map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Conflict),
            "concept correction: race {race}"
        );
        assert_eq!(observed.count(), batches + 1, "one attempted commit");
        assert_eq!(
            total_events(p).await,
            events,
            "race {race}: nothing written"
        );
        assert!(
            p.commit
                .lookup_idempotent(
                    &key(member, "CorrectMeaning", 0x8B550 + race),
                    correct_digest((1, 1, 1), NEW_TEXT, NEW_REASON, 0, &[]),
                )
                .await
                .unwrap()
                .is_none(),
            "race {race}: no receipt"
        );
    }
}

/// Every fault rolls the reacting batch back whole.
async fn rollback_phase(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    clock: &Arc<FakeClock>,
) {
    let none = Choice::none();
    for stage in [
        CommitStage::ContentWrite,
        CommitStage::AfterFirstEvent,
        CommitStage::ProjectionUpdate,
        CommitStage::IdempotencyRecord,
        CommitStage::TransactionCommit,
    ] {
        let store = world(h, owner, member).await;
        let p = &store.p;
        let ids = FakeId::new(0x8B900, 0x8B900);
        let real = ObservedCommit::new(p.commit.clone(), false);
        let committing = store.commands(&real, &ids, clock, (owner, member));
        committing.statement(member, 0x8B901).await;
        concepts(&committing, 0x8B910).await;
        register(&committing, &ids, 0x8B920).await;
        link(
            &committing,
            0x8B930,
            end(1, 1, 1),
            LinkTargetKindWire::Claim,
            Some(CLAIM_A_BODY),
        )
        .await;
        let capture = ObservedCommit::new(p.commit.clone(), true);
        let capturing = store.commands(&capture, &ids, clock, (owner, member));
        assert_eq!(
            capturing
                .correct(
                    None,
                    member,
                    0x8B940,
                    (1, 1, 1),
                    (NEW_TEXT, NEW_REASON),
                    &none
                )
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::Unavailable)
        );
        let candidate = capture.last();
        assert_eq!(
            candidate.events.iter().map(event_kind).collect::<Vec<_>>(),
            [
                "MeaningCorrected",
                "TopicContextAdvanced",
                "ReconsiderationOpened",
                "JudgmentRequested"
            ]
        );
        assert_eq!(candidate.content_writes.len(), 2);
        rolled_back(h, p, &candidate, stage).await;
        replay(p, "concept correction: rollback")
            .await
            .validate_gap_free()
            .unwrap();
    }
}

/// A removed member's retry is not replayed, whatever it recorded.
async fn membership_phase(
    h: &impl PersistenceHarness,
    owner: Uuid,
    member: Uuid,
    clock: &Arc<FakeClock>,
) {
    let none = Choice::none();
    let store = world(h, owner, member).await;
    let p = &store.p;
    let ids = FakeId::new(0x8BB00, 0x8BB00);
    let observed = ObservedCommit::new(p.commit.clone(), false);
    let commands = store.commands(&observed, &ids, clock, (owner, member));
    commands.statement(member, 0x8BB01).await;
    concepts(&commands, 0x8BB10).await;
    register(&commands, &ids, 0x8BB20).await;
    link(
        &commands,
        0x8BB30,
        end(1, 1, 1),
        LinkTargetKindWire::Claim,
        Some(CLAIM_A_BODY),
    )
    .await;
    let receipt = commands
        .correct(
            None,
            member,
            0x8BB40,
            (1, 1, 1),
            (NEW_TEXT, NEW_REASON),
            &none,
        )
        .await
        .expect("concept correction: membership fixture");
    assert_eq!(numbers(&receipt), (1, 1, 2));
    let topic = stream_len(p, TOPIC).await;
    let mut removal = batch(owner, 0x8BB50, &[(TOPIC, topic, 1)]);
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
        .expect("concept correction: removal");
    let batches = observed.count();
    let events = total_events(p).await;
    for who in [member, OUTSIDER] {
        assert_eq!(
            commands
                .correct(None, who, 0x8BB40, (1, 1, 1), (NEW_TEXT, NEW_REASON), &none)
                .await
                .map(|receipt| numbers(&receipt)),
            Err(WorkbenchError::NotFound),
            "concept correction: {who} is refused"
        );
    }
    assert_eq!(observed.count(), batches);
    assert_eq!(total_events(p).await, events);
    assert_eq!(
        stream_len(p, OTHER_TOPIC).await,
        1,
        "another topic is untouched"
    );
}
