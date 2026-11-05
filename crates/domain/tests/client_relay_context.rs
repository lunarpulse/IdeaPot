// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client statements that change the existing context: the new cause
//! vocabulary, the marked targets and their goldens, the record-answer
//! decision order with marks, normalization, `context_cause` and the fold.
use ideapot_domain::{
    access::TopicAccessFacts,
    agreement::decision_stream_id,
    canonicalize,
    cause::{valid_context_change, ChangeCause, ChangeCauseKind, ChangeTarget},
    client_relay::*,
    topic::{ContentRef, TopicContextAdvanced},
    DomainEvent,
};
use ideapot_kernel::canonical::CanonicalEncode;
use ideapot_kernel::Uuid;

const TOPIC: Uuid = Uuid::from_u128(1);
/// The topic owner, a related member.
const O: Uuid = Uuid::from_u128(11);
/// A current member who is not related.
const C: Uuid = Uuid::from_u128(13);
/// Not a member.
const E: Uuid = Uuid::from_u128(15);
/// Claims in record order, an invariant, another topic's claim.
const A: Uuid = Uuid::from_u128(20);
const A2: Uuid = Uuid::from_u128(21);
const I: Uuid = Uuid::from_u128(30);
const OTHER_TOPIC_CLAIM: Uuid = Uuid::from_u128(40);

/// 2025-11-03T00:00:00Z, the entry 1 golden's source date.
const SAID: i64 = 1_762_128_000_000_000;
const DAY: i64 = 86_400_000_000;

fn id(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn r(n: u128, version: u64) -> ContentRef {
    ContentRef {
        content_id: id(n),
        version,
    }
}

fn encode_hex<T: CanonicalEncode>(value: &T) -> String {
    canonicalize(value)
        .as_bytes()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

fn regen_or_assert(file: &str, actual: &str, expected: &str) {
    assert_eq!(
        actual,
        expected.trim(),
        "canonical golden mismatch for {file}"
    );
}

fn claim(id: Uuid, version: u64) -> ClientContextMark {
    ClientContextMark::Claim { id, version }
}

fn invariant(id: Uuid, version: u64) -> ClientContextMark {
    ClientContextMark::Invariant { id, version }
}

fn decision(version: u64) -> ClientContextMark {
    ClientContextMark::Decision { version }
}

/// One topic at v7 with one kept question: claims A (v1) and A2 (v2), the
/// invariant I (v2) and the decision at wording v3.
struct Fx {
    facts: TopicAccessFacts,
    state: ClientRelayState,
    context: ClientContextFacts,
}

impl Fx {
    fn new() -> Self {
        let mut state = ClientRelayState::default();
        evolve(
            &mut state,
            id(900),
            &ClientRelayEvent::ClientQuestionPosed(ClientQuestionPosed {
                question: 1,
                topic_id: TOPIC,
                topic_version: 7,
                author: C,
                body: r(100, 1),
            }),
        )
        .expect("posed");
        Self {
            facts: TopicAccessFacts {
                topic_id: TOPIC,
                members: [O, C].into(),
                related: [O].into(),
                version: 7,
            },
            state,
            context: ClientContextFacts {
                claims: vec![(A, 1), (A2, 2)],
                invariants: vec![(I, 2)],
                decision: Some((decision_stream_id(TOPIC), 3)),
            },
        }
    }

    fn command(&self, recorder: Uuid, changes: Vec<ClientContextMark>) -> RecordClientAnswer {
        RecordClientAnswer {
            topic_id: TOPIC,
            statement_id: id(2),
            recorder,
            question: 1,
            quote: r(6, 1),
            speaker: r(7, 1),
            channel: ClientChannel::Meeting,
            source_time_micros: SAID,
            recorded_at_micros: SAID + DAY,
            changes,
        }
    }

    fn decide(
        &self,
        command: RecordClientAnswer,
    ) -> Result<ClientStatementRecorded, ClientRelayError> {
        decide_record_answer(&self.facts, &self.state, &self.context, command)
    }

    fn marks(
        &self,
        changes: Vec<ClientContextMark>,
    ) -> Result<Option<Vec<ClientContextTarget>>, ClientRelayError> {
        self.decide(self.command(C, changes))
            .map(|recorded| recorded.changes)
    }
}

// ── Cause vocabulary ────────────────────────────────────────────────────────

#[test]
fn valid_context_change_covers_every_kind_and_target() {
    let kinds = [
        ChangeCauseKind::MaterialRevised,
        ChangeCauseKind::MaterialWithdrawn,
        ChangeCauseKind::MaterialAccessLost,
        ChangeCauseKind::ClaimCorrected,
        ChangeCauseKind::InvariantRevised,
        ChangeCauseKind::PremiseChanged,
        ChangeCauseKind::ParticipationScopeAccepted,
        ChangeCauseKind::ClientStatementRecorded,
    ];
    let targets = [
        ChangeTarget::Material { id: id(2) },
        ChangeTarget::Claim { id: id(2) },
        ChangeTarget::Invariant { id: id(2) },
        ChangeTarget::Decision { id: id(2) },
        ChangeTarget::ScopeObjection { id: id(2) },
        ChangeTarget::ClientStatement { id: id(2) },
    ];
    for kind in kinds {
        for target in targets {
            let cause = ChangeCause {
                kind,
                target,
                event_id: id(9),
            };
            let nonmaterial = matches!(
                (kind, target),
                (ChangeCauseKind::ClaimCorrected, ChangeTarget::Claim { .. })
                    | (
                        ChangeCauseKind::InvariantRevised,
                        ChangeTarget::Invariant { .. }
                    )
                    | (
                        ChangeCauseKind::PremiseChanged,
                        ChangeTarget::Decision { .. }
                    )
                    | (
                        ChangeCauseKind::ParticipationScopeAccepted,
                        ChangeTarget::ScopeObjection { .. }
                    )
                    | (
                        ChangeCauseKind::ClientStatementRecorded,
                        ChangeTarget::ClientStatement { .. }
                    )
            );
            let material = matches!(target, ChangeTarget::Material { .. })
                && matches!(
                    kind,
                    ChangeCauseKind::MaterialRevised
                        | ChangeCauseKind::MaterialWithdrawn
                        | ChangeCauseKind::MaterialAccessLost
                );
            let case = format!("{kind:?} {target:?}");
            assert_eq!(
                valid_context_change(None, None, Some(&cause)),
                nonmaterial,
                "{case}"
            );
            assert_eq!(
                valid_context_change(Some(id(2)), Some(2), Some(&cause)),
                material,
                "{case}"
            );
            assert_eq!(
                valid_context_change(Some(id(2)), Some(1), Some(&cause)),
                material && kind != ChangeCauseKind::MaterialRevised,
                "{case}"
            );
            assert!(
                !valid_context_change(Some(id(2)), None, Some(&cause)),
                "{case}"
            );
            assert!(!valid_context_change(None, Some(2), Some(&cause)), "{case}");
            assert!(
                !valid_context_change(Some(id(99)), Some(2), Some(&cause)),
                "{case}"
            );
            assert!(
                !valid_context_change(Some(id(2)), Some(0), Some(&cause)),
                "{case}"
            );
        }
    }
    assert!(valid_context_change(Some(id(2)), Some(2), None));
    assert!(!valid_context_change(Some(id(2)), Some(1), None));
    assert!(!valid_context_change(None, None, None));
}

#[test]
fn client_statement_cause_tags_are_frozen_and_additive() -> Result<(), serde_json::Error> {
    assert_eq!(
        encode_hex(&ChangeCauseKind::ClientStatementRecorded),
        "01650000000000000017436c69656e7453746174656d656e745265636f72646564"
    );
    assert_eq!(
        encode_hex(&ChangeTarget::ClientStatement { id: id(2) }),
        "016d000000000000000200000000000000026964000000000000002e0173000000000000002430303030303030302d303030302d303030302d303030302d30303030303030303030303200000000000000046b696e6400000000000000190173000000000000000f436c69656e7453746174656d656e74"
    );
    // Existing tags keep their bytes.
    assert_eq!(
        encode_hex(&ChangeCauseKind::PremiseChanged),
        "0165000000000000000e5072656d6973654368616e676564"
    );
    assert_eq!(
        encode_hex(&ChangeCauseKind::ParticipationScopeAccepted),
        "0165000000000000001a50617274696369706174696f6e53636f70654163636570746564"
    );
    assert_eq!(
        encode_hex(&ChangeTarget::ScopeObjection { id: id(2) }),
        "016d000000000000000200000000000000026964000000000000002e0173000000000000002430303030303030302d303030302d303030302d303030302d30303030303030303030303200000000000000046b696e6400000000000000180173000000000000000e53636f70654f626a656374696f6e"
    );
    assert_eq!(
        serde_json::to_string(&ChangeCauseKind::ClientStatementRecorded)?,
        r#""ClientStatementRecorded""#
    );
    assert_eq!(
        serde_json::to_string(&ChangeTarget::ClientStatement { id: id(2) })?,
        format!(r#"{{"ClientStatement":{{"id":"{}"}}}}"#, id(2))
    );
    let cause = statement_cause();
    let round: ChangeCause = serde_json::from_str(&serde_json::to_string(&cause)?)?;
    assert_eq!(round, cause);
    Ok(())
}

// ── Goldens and shape ───────────────────────────────────────────────────────

/// The entry 1 golden statement.
fn golden_recorded() -> ClientStatementRecorded {
    ClientStatementRecorded {
        statement: 1,
        statement_id: id(2),
        topic_id: id(1),
        topic_version: 7,
        kind: ClientStatementKind::Answer { question: 1 },
        quote: r(6, 1),
        speaker: r(7, 1),
        channel: ClientChannel::Email,
        source_time_micros: SAID,
        recorder: id(4),
        changes: None,
        supersedes: None,
    }
}

fn golden_marked() -> ClientStatementRecorded {
    ClientStatementRecorded {
        changes: Some(vec![
            ClientContextTarget::Claim {
                id: id(8),
                version: 1,
            },
            ClientContextTarget::Invariant {
                id: id(9),
                version: 2,
            },
            ClientContextTarget::Decision {
                id: decision_stream_id(id(1)),
                version: 1,
            },
        ]),
        ..golden_recorded()
    }
}

fn statement_cause() -> ChangeCause {
    ChangeCause {
        kind: ChangeCauseKind::ClientStatementRecorded,
        target: ChangeTarget::ClientStatement { id: id(2) },
        event_id: id(10),
    }
}

#[test]
fn marked_statement_and_its_context_advance_replay_static_canonical_goldens() {
    let marked =
        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(golden_marked()));
    regen_or_assert(
        "client_relay_statement_recorded_context.canonical.hex",
        &encode_hex(&marked),
        include_str!("golden/client_relay_statement_recorded_context.canonical.hex"),
    );
    let advanced = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: id(1),
        material_id: None,
        material_version: None,
        cause: Some(statement_cause()),
        advanced_by: id(4),
    });
    regen_or_assert(
        "topic_context_advanced_client_statement.canonical.hex",
        &encode_hex(&advanced),
        include_str!("golden/topic_context_advanced_client_statement.canonical.hex"),
    );
}

#[test]
fn an_unmarked_statement_keeps_the_entry_1_bytes() {
    let unmarked =
        DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(golden_recorded()));
    assert_eq!(
        encode_hex(&unmarked),
        include_str!("golden/client_relay_statement_recorded.canonical.hex").trim()
    );
}

#[test]
fn the_changes_key_sits_in_name_order_only_when_marked() {
    let key = |name: &str| {
        let mut needle = (name.len() as u64).to_be_bytes().to_vec();
        needle.extend_from_slice(name.as_bytes());
        needle
    };
    let position = |bytes: &[u8], name: &str| {
        let needle = key(name);
        bytes
            .windows(needle.len())
            .position(|window| window == needle)
    };
    let marked = canonicalize(&golden_marked());
    let bytes = marked.as_bytes();
    let channel = position(bytes, "channel").expect("channel");
    let changes = position(bytes, "changes").expect("changes");
    let event_type = position(bytes, "event_type").expect("event_type");
    // Name order: `changes` < `channel` < `event_type`.
    assert!(changes < channel && channel < event_type);
    let unmarked = canonicalize(&golden_recorded());
    assert_eq!(position(unmarked.as_bytes(), "changes"), None);
}

#[test]
fn a_target_encodes_like_a_change_target_with_its_version() {
    assert_eq!(
        encode_hex(&ClientContextTarget::Claim {
            id: id(8),
            version: 1
        }),
        "016d000000000000000300000000000000026964000000000000002e0173000000000000002430303030303030302d303030302d303030302d303030302d30303030303030303030303800000000000000046b696e64000000000000000f01730000000000000005436c61696d000000000000000776657273696f6e000000000000000b0175000000000000000131"
    );
}

#[test]
fn serde_is_externally_tagged_and_omits_unmarked_changes() -> Result<(), serde_json::Error> {
    assert_eq!(
        serde_json::to_string(&ClientContextTarget::Claim {
            id: id(8),
            version: 1
        })?,
        format!(r#"{{"Claim":{{"id":"{}","version":1}}}}"#, id(8))
    );
    assert_eq!(
        serde_json::to_string(&ClientContextTarget::Invariant {
            id: id(9),
            version: 2
        })?,
        format!(r#"{{"Invariant":{{"id":"{}","version":2}}}}"#, id(9))
    );
    assert_eq!(
        serde_json::to_string(&ClientContextTarget::Decision {
            id: id(3),
            version: 1
        })?,
        format!(r#"{{"Decision":{{"id":"{}","version":1}}}}"#, id(3))
    );
    let unmarked =
        serde_json::to_string(&ClientRelayEvent::ClientStatementRecorded(golden_recorded()))?;
    assert!(!unmarked.contains("changes"));
    let marked = ClientRelayEvent::ClientStatementRecorded(golden_marked());
    let json = serde_json::to_string(&marked)?;
    assert!(json.contains(r#""changes":[{"Claim":"#));
    let round: ClientRelayEvent = serde_json::from_str(&json)?;
    assert_eq!(round, marked);
    // Entry 1 payloads (no `changes` key) still decode, unmarked.
    let old: ClientRelayEvent = serde_json::from_str(&unmarked)?;
    assert_eq!(
        old,
        ClientRelayEvent::ClientStatementRecorded(golden_recorded())
    );
    Ok(())
}

// ── Record answer with marks ─────────────────────────────────────────────────

#[test]
fn an_unmarked_answer_records_no_changes() {
    let fx = Fx::new();
    assert_eq!(fx.marks(Vec::new()), Ok(None));
    // No facts at all still records an unmarked answer.
    let recorded = decide_record_answer(
        &fx.facts,
        &fx.state,
        &ClientContextFacts::default(),
        fx.command(C, Vec::new()),
    )
    .expect("unmarked");
    assert_eq!(recorded.changes, None);
    assert_eq!(context_cause(id(10), &recorded), None);
}

#[test]
fn record_answer_checks_member_question_date_marks_versions_references_then_numbers() {
    let fx = Fx::new();
    let nine = || {
        vec![
            claim(A, 1),
            claim(A2, 2),
            invariant(I, 2),
            decision(3),
            claim(id(50), 1),
            claim(id(51), 1),
            claim(id(52), 1),
            claim(id(53), 1),
            claim(id(54), 1),
        ]
    };
    // Everything wrong at once: each step must win over the later ones.
    let worst = |mut command: RecordClientAnswer| {
        command.source_time_micros = command.recorded_at_micros + DAY + 1;
        command.quote.version = 0;
        command.speaker.version = 0;
        command
    };
    // 1. Not a current member.
    assert_eq!(
        fx.decide(worst(fx.command(E, nine()))),
        Err(ClientRelayError::NotMember)
    );
    // 2. No such question.
    let mut command = worst(fx.command(C, nine()));
    command.question = 2;
    assert_eq!(fx.decide(command), Err(ClientRelayError::NoSuchQuestion));
    // 3. Said after recording.
    assert_eq!(
        fx.decide(worst(fx.command(C, nine()))),
        Err(ClientRelayError::SaidAfterRecording)
    );
    let refs_bad = |mut command: RecordClientAnswer| {
        command.quote.version = 0;
        command
    };
    // 4. More than 8 marks, even when one repeats.
    let mut too_many = nine();
    too_many[8] = claim(A, 1);
    assert_eq!(
        fx.decide(refs_bad(fx.command(C, too_many))),
        Err(ClientRelayError::TooManyContextTargets)
    );
    // 5. A repeated target wins over an unknown, a version 0 and a stale one.
    assert_eq!(
        fx.decide(refs_bad(
            fx.command(C, vec![claim(id(99), 0), claim(A, 9), claim(A, 9)])
        )),
        Err(ClientRelayError::DuplicateContextTarget)
    );
    // 6. An unknown target wins over a stale one, wherever it sits.
    assert_eq!(
        fx.decide(refs_bad(fx.command(C, vec![claim(A, 9), claim(id(99), 1)]))),
        Err(ClientRelayError::NoSuchContextTarget)
    );
    // 7. A stale version is a conflict.
    assert_eq!(
        fx.decide(refs_bad(fx.command(C, vec![claim(A, 2)]))),
        Err(ClientRelayError::Conflict)
    );
    // 8. References.
    assert_eq!(
        fx.decide(refs_bad(fx.command(C, vec![claim(A, 1)]))),
        Err(ClientRelayError::InvalidContentReference)
    );
    // 9. Numbers.
    let recorded = fx.decide(fx.command(C, vec![claim(A, 1)])).expect("marked");
    assert_eq!(recorded.statement, 1);
}

#[test]
fn eight_marks_are_allowed_and_nine_are_not() {
    let mut fx = Fx::new();
    fx.context.claims = (0..9u128).map(|n| (id(60 + n), 1)).collect();
    let marks = |count: u128| (0..count).map(|n| claim(id(60 + n), 1)).collect::<Vec<_>>();
    assert_eq!(MAX_CONTEXT_TARGETS, 8);
    let eight = fx.marks(marks(8)).expect("eight").expect("marked");
    assert_eq!(eight.len(), 8);
    assert_eq!(
        fx.marks(marks(9)),
        Err(ClientRelayError::TooManyContextTargets)
    );
}

#[test]
fn duplicates_are_the_same_kind_and_id_or_the_decision_twice() {
    let fx = Fx::new();
    for marks in [
        vec![claim(A, 1), claim(A, 1)],
        vec![invariant(I, 2), claim(A, 1), invariant(I, 2)],
        vec![decision(3), decision(3)],
        vec![decision(3), decision(2)],
        vec![claim(A, 1), claim(A, 2)],
    ] {
        assert_eq!(
            fx.marks(marks.clone()),
            Err(ClientRelayError::DuplicateContextTarget),
            "{marks:?}"
        );
    }
}

#[test]
fn every_target_outside_the_facts_gets_the_same_refusal() {
    let fx = Fx::new();
    let mut no_decision = Fx::new();
    no_decision.context.decision = None;
    for marks in [
        // A random id.
        vec![claim(id(99), 1)],
        // Another topic's claim.
        vec![claim(OTHER_TOPIC_CLAIM, 1)],
        // A material id, which is never a target.
        vec![claim(r(500, 1).content_id, 1)],
        // An invariant id marked as a claim, a claim as an invariant, the
        // decision stream as a claim.
        vec![claim(I, 2)],
        vec![invariant(A, 1)],
        vec![claim(decision_stream_id(TOPIC), 3)],
        // Version 0.
        vec![claim(A, 0)],
        vec![invariant(I, 0)],
        vec![decision(0)],
    ] {
        assert_eq!(
            fx.marks(marks.clone()),
            Err(ClientRelayError::NoSuchContextTarget),
            "{marks:?}"
        );
    }
    // A decision mark without a decision.
    assert_eq!(
        no_decision.marks(vec![decision(1)]),
        Err(ClientRelayError::NoSuchContextTarget)
    );
}

#[test]
fn a_mark_must_name_the_current_version() {
    let fx = Fx::new();
    for marks in [
        vec![claim(A2, 1)],
        vec![invariant(I, 1)],
        vec![invariant(I, 3)],
        vec![decision(2)],
        vec![claim(A, 1), decision(4)],
    ] {
        assert_eq!(
            fx.marks(marks.clone()),
            Err(ClientRelayError::Conflict),
            "{marks:?}"
        );
    }
}

#[test]
fn targets_are_normalized_to_claims_then_invariants_then_the_decision() {
    let fx = Fx::new();
    let changes = fx
        .marks(vec![
            decision(3),
            claim(A2, 2),
            invariant(I, 2),
            claim(A, 1),
        ])
        .expect("marked");
    assert_eq!(
        changes,
        Some(vec![
            ClientContextTarget::Claim { id: A, version: 1 },
            ClientContextTarget::Claim { id: A2, version: 2 },
            ClientContextTarget::Invariant { id: I, version: 2 },
            ClientContextTarget::Decision {
                id: decision_stream_id(TOPIC),
                version: 3,
            },
        ])
    );
    // The marked version is the recorded version.
    assert_eq!(
        fx.marks(vec![invariant(I, 2)]),
        Ok(Some(vec![ClientContextTarget::Invariant {
            id: I,
            version: 2
        }]))
    );
}

#[test]
fn the_pure_check_needs_no_topic_state() {
    assert_eq!(check_context_marks(&[]), Ok(()));
    assert_eq!(
        check_context_marks(&[claim(id(99), 1), decision(1)]),
        Ok(())
    );
    let nine: Vec<_> = (0..9u128).map(|n| claim(id(60 + n), 1)).collect();
    assert_eq!(
        check_context_marks(&nine),
        Err(ClientRelayError::TooManyContextTargets)
    );
    assert_eq!(
        check_context_marks(&[decision(1), decision(1)]),
        Err(ClientRelayError::DuplicateContextTarget)
    );
    assert_eq!(
        check_context_marks(&[invariant(I, 0)]),
        Err(ClientRelayError::NoSuchContextTarget)
    );
}

// ── Cause and fold ──────────────────────────────────────────────────────────

#[test]
fn only_a_marked_statement_carries_a_cause() {
    assert_eq!(context_cause(id(10), &golden_recorded()), None);
    assert_eq!(
        context_cause(id(10), &golden_marked()),
        Some(statement_cause())
    );
    let fx = Fx::new();
    let recorded = fx.decide(fx.command(C, vec![claim(A, 1)])).expect("marked");
    let cause = context_cause(id(77), &recorded).expect("cause");
    assert_eq!(cause.kind, ChangeCauseKind::ClientStatementRecorded);
    assert_eq!(cause.target, ChangeTarget::ClientStatement { id: id(2) });
    assert_eq!(cause.event_id, id(77));
    assert!(valid_context_change(None, None, Some(&cause)));
}

#[test]
fn the_fold_keeps_marked_statements_and_rejects_an_empty_mark_list() {
    let fx = Fx::new();
    let mut state = fx.state.clone();
    let marked = fx.decide(fx.command(C, vec![claim(A, 1)])).expect("marked");
    evolve(
        &mut state,
        id(901),
        &ClientRelayEvent::ClientStatementRecorded(marked.clone()),
    )
    .expect("marked statement folds");
    assert_eq!(state.statements[0].recorded, marked);
    let mut state = fx.state.clone();
    let before = state.clone();
    let empty = ClientStatementRecorded {
        changes: Some(Vec::new()),
        ..marked
    };
    assert_eq!(
        evolve(
            &mut state,
            id(901),
            &ClientRelayEvent::ClientStatementRecorded(empty)
        ),
        Err(ClientRelayError::OutOfOrder)
    );
    assert_eq!(state, before);
}

#[test]
fn mark_errors_have_their_fixed_wording() {
    let cases = [
        (
            ClientRelayError::TooManyContextTargets,
            "Mark at most 8 records the client's words change.",
        ),
        (
            ClientRelayError::DuplicateContextTarget,
            "Mark each claim, invariant or the decision only once.",
        ),
        (
            ClientRelayError::NoSuchContextTarget,
            "Choose what the client's words change from this topic's claims, invariants and decision.",
        ),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
        assert!(!text.contains('-'));
    }
}
