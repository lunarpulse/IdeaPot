// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client opinions and team interpretations: the opinion statement kind and
//! its goldens, the record-opinion decision order, the relay lookups, the
//! claim citation fields and their goldens, `cite_statements` and the claim
//! decisions and fold with citations.
use ideapot_domain::{
    access::TopicAccessFacts,
    canonicalize,
    claim::{
        self, decide_record, decide_review, ClaimError, ClaimRecorded, ClaimReviewed, ClaimState,
        ClientStatementCitation, ContributionForm, EpistemicState, MaterialCitation, RecordClaim,
        ReviewClaim,
    },
    client_relay::*,
    topic::ContentRef,
    DomainEvent,
};
use ideapot_kernel::canonical::CanonicalEncode;
use ideapot_kernel::Uuid;

const TOPIC: Uuid = Uuid::from_u128(1);
/// Another topic.
const OTHER: Uuid = Uuid::from_u128(2);
/// The topic owner, a related member.
const O: Uuid = Uuid::from_u128(11);
/// A current member who is not related.
const C: Uuid = Uuid::from_u128(13);
/// Not a member.
const E: Uuid = Uuid::from_u128(15);
/// A claim of the topic at v1, the one record an opinion may mark here.
const A: Uuid = Uuid::from_u128(20);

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

/// The position of a length-prefixed canonical map key in the bytes.
fn key_position(bytes: &[u8], name: &str) -> Option<usize> {
    let mut needle = (name.len() as u64).to_be_bytes().to_vec();
    needle.extend_from_slice(name.as_bytes());
    bytes
        .windows(needle.len())
        .position(|window| window == needle.as_slice())
}

fn citation(n: u128, version: u64) -> ClientStatementCitation {
    ClientStatementCitation {
        statement_id: id(n),
        version,
    }
}

fn cite(statement: u64, version: u64) -> StatementCite {
    StatementCite { statement, version }
}

fn mark(id: Uuid, version: u64) -> ClientContextMark {
    ClientContextMark::Claim { id, version }
}

// ── Goldens and shape ───────────────────────────────────────────────────────

/// The entry 1 golden statement as an opinion.
fn golden_opinion() -> ClientStatementRecorded {
    ClientStatementRecorded {
        statement: 1,
        statement_id: id(2),
        topic_id: id(1),
        topic_version: 7,
        kind: ClientStatementKind::Opinion,
        quote: r(6, 1),
        speaker: r(7, 1),
        channel: ClientChannel::Email,
        source_time_micros: SAID,
        recorder: id(4),
        changes: None,
        supersedes: None,
    }
}

/// The `workbench_claim_recorded` golden claim with the given citations.
fn golden_claim(interprets: Option<Vec<ClientStatementCitation>>) -> ClaimRecorded {
    ClaimRecorded {
        proposal_origin: None,
        schema_version: 1,
        topic_id: id(1),
        claim_id: id(14),
        body: r(15, 1),
        form: ContributionForm::Insight,
        state: EpistemicState::ConditionalAssumption,
        evidence: vec![MaterialCitation {
            material_id: id(9),
            version: 1,
        }],
        condition: Some(r(16, 1)),
        scope: None,
        review_result: None,
        contributor: id(2),
        interprets,
    }
}

/// The `workbench_claim_reviewed` golden review with the given citations.
fn golden_review(interprets: Option<Vec<ClientStatementCitation>>) -> ClaimReviewed {
    ClaimReviewed {
        schema_version: 1,
        topic_id: id(1),
        claim_id: id(14),
        state: EpistemicState::VerifiedFact,
        evidence: vec![MaterialCitation {
            material_id: id(9),
            version: 1,
        }],
        condition: Some(r(16, 2)),
        result: r(17, 1),
        reviewer: id(2),
        interprets,
    }
}

#[test]
fn opinions_and_citations_replay_static_canonical_goldens() {
    let cases = [
        (
            "client_relay_statement_recorded_opinion",
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(golden_opinion())),
            include_str!("golden/client_relay_statement_recorded_opinion.canonical.hex"),
        ),
        (
            "workbench_claim_recorded_interprets",
            DomainEvent::ClaimRecorded(golden_claim(Some(vec![citation(20, 1), citation(21, 1)]))),
            include_str!("golden/workbench_claim_recorded_interprets.canonical.hex"),
        ),
        (
            "workbench_claim_reviewed_interprets",
            DomainEvent::ClaimReviewed(golden_review(Some(vec![citation(20, 1)]))),
            include_str!("golden/workbench_claim_reviewed_interprets.canonical.hex"),
        ),
        (
            "workbench_claim_reviewed_interprets_cleared",
            DomainEvent::ClaimReviewed(golden_review(Some(Vec::new()))),
            include_str!("golden/workbench_claim_reviewed_interprets_cleared.canonical.hex"),
        ),
    ];
    for (name, event, expected) in cases {
        regen_or_assert(
            &format!("{name}.canonical.hex"),
            &encode_hex(&event),
            expected,
        );
    }
}

#[test]
fn claims_without_citations_keep_the_earlier_golden_bytes() {
    assert_eq!(
        encode_hex(&DomainEvent::ClaimRecorded(golden_claim(None))),
        include_str!("golden/workbench_claim_recorded.canonical.hex").trim()
    );
    assert_eq!(
        encode_hex(&DomainEvent::ClaimReviewed(golden_review(None))),
        include_str!("golden/workbench_claim_reviewed.canonical.hex").trim()
    );
    // An answer keeps the entry 1 bytes.
    let answer = ClientStatementRecorded {
        kind: ClientStatementKind::Answer { question: 1 },
        ..golden_opinion()
    };
    assert_eq!(
        encode_hex(&DomainEvent::ClientRelay(
            ClientRelayEvent::ClientStatementRecorded(answer)
        )),
        include_str!("golden/client_relay_statement_recorded.canonical.hex").trim()
    );
}

#[test]
fn the_opinion_kind_is_a_map_with_only_its_tag() {
    assert_eq!(
        encode_hex(&ClientStatementKind::Opinion),
        "016d000000000000000100000000000000046b696e640000000000000011017300000000000000074f70696e696f6e"
    );
    let opinion = canonicalize(&golden_opinion());
    assert_eq!(key_position(opinion.as_bytes(), "question"), None);
    assert!(key_position(opinion.as_bytes(), "kind").is_some());
    // The answer kind keeps its entry 1 bytes.
    assert_eq!(
        encode_hex(&ClientStatementKind::Answer { question: 1 }),
        "016d000000000000000200000000000000046b696e64000000000000001001730000000000000006416e7377657200000000000000087175657374696f6e000000000000000b0175000000000000000131"
    );
}

#[test]
fn a_citation_is_a_map_of_the_statement_id_and_version() {
    assert_eq!(
        encode_hex(&citation(20, 1)),
        "016d0000000000000002000000000000000c73746174656d656e745f6964000000000000002e0173000000000000002430303030303030302d303030302d303030302d303030302d303030303030303030303134000000000000000776657273696f6e000000000000000b0175000000000000000131"
    );
}

#[test]
fn the_interprets_key_sits_in_name_order_only_when_present() {
    let mut claim = golden_claim(Some(vec![citation(20, 1)]));
    claim.review_result = Some(r(17, 1));
    let recorded = canonicalize(&claim);
    let bytes = recorded.as_bytes();
    let form = key_position(bytes, "form").expect("form");
    let interprets = key_position(bytes, "interprets").expect("interprets");
    let review_result = key_position(bytes, "review_result").expect("review_result");
    assert!(form < interprets && interprets < review_result);
    assert_eq!(
        key_position(canonicalize(&golden_claim(None)).as_bytes(), "interprets"),
        None
    );

    let reviewed = canonicalize(&golden_review(Some(Vec::new())));
    let bytes = reviewed.as_bytes();
    let evidence = key_position(bytes, "evidence").expect("evidence");
    let interprets = key_position(bytes, "interprets").expect("present-empty interprets");
    let result = key_position(bytes, "result").expect("result");
    assert!(evidence < interprets && interprets < result);
    assert_eq!(
        key_position(canonicalize(&golden_review(None)).as_bytes(), "interprets"),
        None
    );
}

#[test]
fn serde_keeps_the_answer_shape_and_omits_absent_citations() -> Result<(), serde_json::Error> {
    assert_eq!(
        serde_json::to_string(&ClientStatementKind::Opinion)?,
        r#""Opinion""#
    );
    assert_eq!(
        serde_json::to_string(&ClientStatementKind::Answer { question: 1 })?,
        r#"{"Answer":{"question":1}}"#
    );
    let opinion = ClientRelayEvent::ClientStatementRecorded(golden_opinion());
    let json = serde_json::to_string(&opinion)?;
    assert!(json.contains(r#""kind":"Opinion""#), "{json}");
    assert!(!json.contains("question"), "{json}");
    assert_eq!(serde_json::from_str::<ClientRelayEvent>(&json)?, opinion);

    assert_eq!(
        serde_json::to_string(&citation(20, 1))?,
        format!(r#"{{"statement_id":"{}","version":1}}"#, id(20))
    );
    // Absent citations have no key and read back as `None`.
    let plain = serde_json::to_string(&golden_claim(None))?;
    assert!(!plain.contains("interprets"), "{plain}");
    assert_eq!(
        serde_json::from_str::<ClaimRecorded>(&plain)?,
        golden_claim(None)
    );
    let plain = serde_json::to_string(&golden_review(None))?;
    assert!(!plain.contains("interprets"), "{plain}");
    assert_eq!(
        serde_json::from_str::<ClaimReviewed>(&plain)?,
        golden_review(None)
    );
    // Present citations, and a present-empty clearing review, round-trip.
    let cited = golden_claim(Some(vec![citation(20, 1), citation(21, 1)]));
    let json = serde_json::to_string(&cited)?;
    assert!(
        json.ends_with(&format!(
            r#""interprets":[{{"statement_id":"{}","version":1}},{{"statement_id":"{}","version":1}}]}}"#,
            id(20),
            id(21)
        )),
        "{json}"
    );
    assert_eq!(serde_json::from_str::<ClaimRecorded>(&json)?, cited);
    let cleared = golden_review(Some(Vec::new()));
    let json = serde_json::to_string(&cleared)?;
    assert!(json.ends_with(r#""interprets":[]}"#), "{json}");
    assert_eq!(serde_json::from_str::<ClaimReviewed>(&json)?, cleared);
    Ok(())
}

// ── Relay fold and lookups ──────────────────────────────────────────────────

fn posed(question: u64, topic_id: Uuid) -> ClientRelayEvent {
    ClientRelayEvent::ClientQuestionPosed(ClientQuestionPosed {
        question,
        topic_id,
        topic_version: 7,
        author: C,
        body: r(100 + u128::from(question), 1),
    })
}

fn statement(statement: u64, kind: ClientStatementKind, topic_id: Uuid) -> ClientStatementRecorded {
    ClientStatementRecorded {
        statement,
        statement_id: id(200 + u128::from(statement)),
        topic_id,
        topic_version: 7,
        kind,
        quote: r(300 + u128::from(statement), 1),
        speaker: r(400 + u128::from(statement), 1),
        channel: ClientChannel::Call,
        source_time_micros: SAID,
        recorder: O,
        changes: None,
        supersedes: None,
    }
}

fn answered(number: u64, question: u64, topic_id: Uuid) -> ClientRelayEvent {
    ClientRelayEvent::ClientStatementRecorded(statement(
        number,
        ClientStatementKind::Answer { question },
        topic_id,
    ))
}

fn opined(number: u64, topic_id: Uuid) -> ClientRelayEvent {
    ClientRelayEvent::ClientStatementRecorded(statement(
        number,
        ClientStatementKind::Opinion,
        topic_id,
    ))
}

fn fold(events: &[ClientRelayEvent]) -> Result<ClientRelayState, ClientRelayError> {
    let mut state = ClientRelayState::default();
    for (index, event) in (0u128..).zip(events) {
        evolve(&mut state, id(900 + index), event)?;
    }
    Ok(state)
}

#[test]
fn opinions_share_the_statement_numbers_and_are_never_answers() {
    let state = fold(&[
        opined(1, TOPIC),
        posed(1, TOPIC),
        answered(2, 1, TOPIC),
        opined(3, TOPIC),
        answered(4, 1, TOPIC),
    ])
    .expect("in order");
    assert_eq!(state.version, 5);
    let numbers = |records: Vec<&StatementRecord>| -> Vec<u64> {
        records
            .into_iter()
            .map(|record| record.recorded.statement)
            .collect()
    };
    assert_eq!(numbers(state.opinions().collect()), vec![1, 3]);
    assert_eq!(numbers(state.answers_to(1).collect()), vec![2, 4]);
    // An opinion is never an answer to any question.
    for question in [0, 1, 2, u64::MAX] {
        assert!(state
            .answers_to(question)
            .all(|record| record.recorded.kind != ClientStatementKind::Opinion));
    }
    // Lookups by number and by id find either kind, with the header event id.
    let first = state.statement(1).expect("statement 1");
    assert_eq!(first.event_id, id(900));
    assert_eq!(first.recorded.kind, ClientStatementKind::Opinion);
    assert_eq!(
        state.statement(2).map(|record| record.recorded.kind),
        Some(ClientStatementKind::Answer { question: 1 })
    );
    assert!(state.statement(0).is_none());
    assert!(state.statement(6).is_none());
    assert!(state.statement(u64::MAX).is_none());
    assert_eq!(
        state.statement_by_id(id(203)).map(|record| record.event_id),
        Some(id(903))
    );
    assert!(state.statement_by_id(id(299)).is_none());
    // Every statement is at wording version 1 with its recorded wording.
    assert!(state.statements.iter().all(|record| record.version == 1
        && record.corrections.is_empty()
        && record.superseded_by.is_none()
        && record.current.quote == record.recorded.quote));
}

#[test]
fn the_fold_still_rejects_every_ordering_violation_with_opinions() {
    let violations: [&[ClientRelayEvent]; 6] = [
        // A statement number gap or repeat.
        &[opined(2, TOPIC)],
        &[opined(1, TOPIC), opined(1, TOPIC)],
        &[opined(1, TOPIC), posed(1, TOPIC), answered(1, 1, TOPIC)],
        // Another topic after an opinion-first stream, question or statement.
        &[opined(1, TOPIC), opined(2, OTHER)],
        &[opined(1, TOPIC), posed(1, OTHER)],
        // An answer to a question that does not exist, even after opinions.
        &[opined(1, TOPIC), answered(2, 1, TOPIC)],
    ];
    for events in violations {
        assert_eq!(
            fold(events),
            Err(ClientRelayError::OutOfOrder),
            "{events:?}"
        );
    }
    // An empty mark list is still rejected for an opinion.
    let mut state = fold(&[opined(1, TOPIC)]).expect("opined");
    let before = state.clone();
    let empty = ClientStatementRecorded {
        changes: Some(Vec::new()),
        ..statement(2, ClientStatementKind::Opinion, TOPIC)
    };
    assert_eq!(
        evolve(
            &mut state,
            id(1),
            &ClientRelayEvent::ClientStatementRecorded(empty)
        ),
        Err(ClientRelayError::OutOfOrder)
    );
    assert_eq!(state, before);
}

// ── Record opinion ───────────────────────────────────────────────────────────

/// One topic at v7: owner O related, C a member only, E an outsider, the
/// claim A at v1, and no question kept.
struct Fx {
    facts: TopicAccessFacts,
    state: ClientRelayState,
    context: ClientContextFacts,
}

impl Fx {
    fn new() -> Self {
        Self {
            facts: TopicAccessFacts {
                topic_id: TOPIC,
                members: [O, C].into(),
                related: [O].into(),
                version: 7,
            },
            state: ClientRelayState::default(),
            context: ClientContextFacts {
                claims: vec![(A, 1)],
                ..ClientContextFacts::default()
            },
        }
    }

    fn command(&self, recorder: Uuid, changes: Vec<ClientContextMark>) -> RecordClientOpinion {
        RecordClientOpinion {
            topic_id: TOPIC,
            statement_id: id(2),
            recorder,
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
        command: RecordClientOpinion,
    ) -> Result<ClientStatementRecorded, ClientRelayError> {
        decide_record_opinion(&self.facts, &self.state, &self.context, command)
    }
}

#[test]
fn recording_an_opinion_needs_no_question_and_records_no_changes_unmarked() {
    let fx = Fx::new();
    assert_eq!(
        fx.decide(fx.command(C, Vec::new())),
        Ok(ClientStatementRecorded {
            statement: 1,
            statement_id: id(2),
            topic_id: TOPIC,
            topic_version: 7,
            kind: ClientStatementKind::Opinion,
            quote: r(6, 1),
            speaker: r(7, 1),
            channel: ClientChannel::Meeting,
            source_time_micros: SAID,
            recorder: C,
            changes: None,
            supersedes: None,
        })
    );
    let recorded = fx.decide(fx.command(O, Vec::new())).expect("unmarked");
    assert_eq!(context_cause(id(10), &recorded), None);
    // A marked opinion carries its targets and the client statement cause.
    let marked = fx.decide(fx.command(C, vec![mark(A, 1)])).expect("marked");
    assert_eq!(
        marked.changes,
        Some(vec![ClientContextTarget::Claim { id: A, version: 1 }])
    );
    let cause = context_cause(id(10), &marked).expect("cause");
    assert_eq!(
        cause.target,
        ideapot_domain::cause::ChangeTarget::ClientStatement { id: id(2) }
    );
}

#[test]
fn record_opinion_checks_member_date_marks_versions_references_then_numbers() {
    let fx = Fx::new();
    let nine = || {
        let mut marks = vec![mark(A, 1)];
        marks.extend((50..58u128).map(|n| mark(id(n), 1)));
        marks
    };
    // Everything wrong at once: each step must win over the later ones.
    let worst = |mut command: RecordClientOpinion| {
        command.source_time_micros = command.recorded_at_micros + DAY + 1;
        command.quote.version = 0;
        command.speaker.version = 0;
        command
    };
    // 1. Not a current member, or another topic's facts.
    assert_eq!(
        fx.decide(worst(fx.command(E, nine()))),
        Err(ClientRelayError::NotMember)
    );
    let mut command = worst(fx.command(C, nine()));
    command.topic_id = OTHER;
    assert_eq!(fx.decide(command), Err(ClientRelayError::NotMember));
    // 2. Said after recording.
    assert_eq!(
        fx.decide(worst(fx.command(C, nine()))),
        Err(ClientRelayError::SaidAfterRecording)
    );
    let refs_bad = |mut command: RecordClientOpinion| {
        command.quote.version = 0;
        command
    };
    // 3. More than 8 marks, even when one repeats.
    let mut too_many = nine();
    too_many[8] = mark(A, 1);
    assert_eq!(
        fx.decide(refs_bad(fx.command(C, too_many))),
        Err(ClientRelayError::TooManyContextTargets)
    );
    // 4. A repeated target wins over an unknown, a version 0 and a stale one.
    assert_eq!(
        fx.decide(refs_bad(
            fx.command(C, vec![mark(id(99), 0), mark(A, 9), mark(A, 9)])
        )),
        Err(ClientRelayError::DuplicateContextTarget)
    );
    // 5. An unknown target wins over a stale one, wherever it sits.
    assert_eq!(
        fx.decide(refs_bad(fx.command(C, vec![mark(A, 9), mark(id(99), 1)]))),
        Err(ClientRelayError::NoSuchContextTarget)
    );
    // 6. A stale version is a conflict.
    assert_eq!(
        fx.decide(refs_bad(fx.command(C, vec![mark(A, 2)]))),
        Err(ClientRelayError::Conflict)
    );
    // 7. References, quote and speaker alike.
    assert_eq!(
        fx.decide(refs_bad(fx.command(C, vec![mark(A, 1)]))),
        Err(ClientRelayError::InvalidContentReference)
    );
    let mut command = fx.command(C, Vec::new());
    command.speaker.version = 0;
    assert_eq!(
        fx.decide(command),
        Err(ClientRelayError::InvalidContentReference)
    );
    // 8. Numbers follow the stream, shared with answers.
    let mut fx = Fx::new();
    for event in [posed(1, TOPIC), answered(1, 1, TOPIC), opined(2, TOPIC)] {
        let event_id = id(900 + u128::from(fx.state.version));
        evolve(&mut fx.state, event_id, &event).expect("in order");
    }
    let recorded = fx.decide(fx.command(C, Vec::new())).expect("third");
    assert_eq!(
        (recorded.statement, recorded.kind),
        (3, ClientStatementKind::Opinion)
    );
}

#[test]
fn the_opinion_date_boundary_allows_one_day_after_recording_and_no_more() {
    let fx = Fx::new();
    let at = |source_time_micros: i64| {
        let mut command = fx.command(O, Vec::new());
        command.recorded_at_micros = SAID;
        command.source_time_micros = source_time_micros;
        fx.decide(command).map(|recorded| recorded.statement)
    };
    assert_eq!(
        at(SAID + DAY + 1),
        Err(ClientRelayError::SaidAfterRecording)
    );
    assert_eq!(at(SAID + DAY), Ok(1));
    assert_eq!(at(SAID), Ok(1));
    assert_eq!(at(i64::MIN), Ok(1));
}

#[test]
fn the_answer_order_is_unchanged_by_the_shared_stages() {
    let fx = Fx::new();
    // With no question kept, an answer still fails on the question before
    // the date, the marks and the references.
    let mut answer = RecordClientAnswer {
        topic_id: TOPIC,
        statement_id: id(2),
        recorder: C,
        question: 1,
        quote: r(6, 0),
        speaker: r(7, 0),
        channel: ClientChannel::Meeting,
        source_time_micros: SAID + 2 * DAY + 1,
        recorded_at_micros: SAID + DAY,
        changes: vec![mark(id(99), 0)],
    };
    assert_eq!(
        decide_record_answer(&fx.facts, &fx.state, &fx.context, answer.clone()),
        Err(ClientRelayError::NoSuchQuestion)
    );
    answer.recorder = E;
    assert_eq!(
        decide_record_answer(&fx.facts, &fx.state, &fx.context, answer),
        Err(ClientRelayError::NotMember)
    );
}

// ── Cite statements ─────────────────────────────────────────────────────────

/// Nine statements of the topic: an answer (1), then opinions (2..=9).
fn nine_statements() -> ClientRelayState {
    let mut events = vec![posed(1, TOPIC), answered(1, 1, TOPIC)];
    events.extend((2..=9).map(|n| opined(n, TOPIC)));
    fold(&events).expect("in order")
}

fn statement_id(number: u64) -> Uuid {
    id(200 + u128::from(number))
}

#[test]
fn cite_checks_count_repeats_existence_versions_then_orders() {
    let state = nine_statements();
    // 1. More than 8 cites, even with repeats, unknown numbers and version 0.
    let mut nine: Vec<StatementCite> = (1..=8).map(|n| cite(n, 1)).collect();
    nine.push(cite(1, 0));
    assert_eq!(
        cite_statements(&state, TOPIC, &nine),
        Err(ClientRelayError::TooManyCitedStatements)
    );
    // 2. A repeated number wins over an unknown one, a version 0 and a stale
    // one.
    assert_eq!(
        cite_statements(&state, TOPIC, &[cite(999, 0), cite(1, 2), cite(1, 2)]),
        Err(ClientRelayError::DuplicateCitedStatement)
    );
    // The same number at another version is still a repeat.
    assert_eq!(
        cite_statements(&state, TOPIC, &[cite(3, 1), cite(3, 2)]),
        Err(ClientRelayError::DuplicateCitedStatement)
    );
    // 3. An unknown number wins over a stale version, wherever it sits.
    assert_eq!(
        cite_statements(&state, TOPIC, &[cite(1, 2), cite(999, 1)]),
        Err(ClientRelayError::NoSuchClientStatement)
    );
    // 4. A version other than the current one is a conflict.
    for version in [2, u64::MAX] {
        assert_eq!(
            cite_statements(&state, TOPIC, &[cite(1, 1), cite(2, version)]),
            Err(ClientRelayError::Conflict),
            "version {version}"
        );
    }
    // 5. The citations come back in statement-number order.
    assert_eq!(
        cite_statements(&state, TOPIC, &[cite(3, 1), cite(1, 1), cite(2, 1)]),
        Ok(vec![
            ClientStatementCitation {
                statement_id: statement_id(1),
                version: 1
            },
            ClientStatementCitation {
                statement_id: statement_id(2),
                version: 1
            },
            ClientStatementCitation {
                statement_id: statement_id(3),
                version: 1
            },
        ])
    );
    assert_eq!(cite_statements(&state, TOPIC, &[]), Ok(Vec::new()));
}

#[test]
fn eight_cites_are_allowed_and_nine_are_not() {
    let state = nine_statements();
    assert_eq!(MAX_CITED_STATEMENTS, 8);
    let cites = |count: u64| (1..=count).rev().map(|n| cite(n, 1)).collect::<Vec<_>>();
    let eight = cite_statements(&state, TOPIC, &cites(8)).expect("eight");
    assert_eq!(
        eight
            .iter()
            .map(|cited| cited.statement_id)
            .collect::<Vec<_>>(),
        (1..=8).map(statement_id).collect::<Vec<_>>()
    );
    assert_eq!(
        cite_statements(&state, TOPIC, &cites(9)),
        Err(ClientRelayError::TooManyCitedStatements)
    );
}

#[test]
fn every_statement_outside_this_topic_gets_the_same_refusal() {
    let state = nine_statements();
    // Another topic's relay, where statement 1 exists.
    let other = fold(&[opined(1, OTHER), opined(2, OTHER)]).expect("other topic");
    // A state mixing another topic's statement after this topic's one.
    let mut mixed = fold(&[opined(1, TOPIC)]).expect("this topic");
    let foreign = statement(2, ClientStatementKind::Opinion, OTHER);
    mixed.statements.push(StatementRecord {
        event_id: id(999),
        version: 1,
        current: ClientWording {
            quote: foreign.quote.clone(),
            speaker: foreign.speaker.clone(),
            channel: foreign.channel,
            source_time_micros: foreign.source_time_micros,
        },
        corrections: Vec::new(),
        superseded_by: None,
        recorded: foreign,
    });
    let refusals = [
        cite_statements(&state, TOPIC, &[cite(999, 1)]),
        cite_statements(&state, TOPIC, &[cite(0, 1)]),
        cite_statements(&state, TOPIC, &[cite(10, 1)]),
        cite_statements(&state, TOPIC, &[cite(u64::MAX, 1)]),
        cite_statements(&state, TOPIC, &[cite(1, 0)]),
        cite_statements(&ClientRelayState::default(), TOPIC, &[cite(1, 1)]),
        cite_statements(&other, TOPIC, &[cite(1, 1)]),
        cite_statements(&mixed, TOPIC, &[cite(1, 1), cite(2, 1)]),
        cite_statements(&mixed, TOPIC, &[cite(2, 1)]),
    ];
    for refusal in refusals {
        assert_eq!(refusal, Err(ClientRelayError::NoSuchClientStatement));
    }
    // This topic's own statement in the mixed state is still citable.
    assert_eq!(
        cite_statements(&mixed, TOPIC, &[cite(1, 1)]),
        Ok(vec![ClientStatementCitation {
            statement_id: statement_id(1),
            version: 1
        }])
    );
}

#[test]
fn cite_errors_have_their_fixed_wording_without_identifiers() {
    let cases = [
        (
            ClientRelayError::TooManyCitedStatements,
            "Cite at most 8 client statements.",
        ),
        (
            ClientRelayError::DuplicateCitedStatement,
            "Cite each client statement only once.",
        ),
        (
            ClientRelayError::NoSuchClientStatement,
            "Choose client statements recorded in this topic's client relay.",
        ),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
        assert!(!text.contains("0000"), "{text}");
    }
}

// ── Claims with citations ───────────────────────────────────────────────────

fn record(state: EpistemicState, interprets: Vec<ClientStatementCitation>) -> RecordClaim {
    RecordClaim {
        proposal_origin: None,
        claim_id: id(3),
        topic_id: TOPIC,
        body: r(4, 1),
        form: ContributionForm::Claim,
        state,
        evidence: Vec::new(),
        condition: None,
        scope: None,
        review_result: None,
        contributor: O,
        interprets,
    }
}

fn review(state: EpistemicState, interprets: Option<Vec<ClientStatementCitation>>) -> ReviewClaim {
    ReviewClaim {
        claim_id: id(3),
        topic_id: TOPIC,
        state,
        evidence: Vec::new(),
        condition: None,
        result: r(7, 1),
        reviewer: C,
        interprets,
    }
}

fn recorded_claim(interprets: Vec<ClientStatementCitation>) -> ClaimState {
    let event = decide_record(
        &ClaimState::default(),
        record(EpistemicState::Uncertainty, interprets),
    )
    .expect("recorded");
    let mut state = ClaimState::default();
    claim::evolve(&mut state, &DomainEvent::ClaimRecorded(event));
    state
}

fn current(state: &ClaimState) -> Option<Vec<ClientStatementCitation>> {
    state.claim.as_ref().expect("claim").interprets.clone()
}

#[test]
fn recording_maps_no_citations_to_none_and_keeps_the_given_ones() {
    let uncited = decide_record(
        &ClaimState::default(),
        record(EpistemicState::Uncertainty, Vec::new()),
    )
    .expect("uncited");
    assert_eq!(uncited.interprets, None);
    let cited = decide_record(
        &ClaimState::default(),
        record(
            EpistemicState::Uncertainty,
            vec![citation(20, 1), citation(21, 1)],
        ),
    )
    .expect("cited");
    assert_eq!(
        cited.interprets,
        Some(vec![citation(20, 1), citation(21, 1)])
    );
    // Any form and any state but a verified fact needs nothing else.
    for state in [
        EpistemicState::IfPremise,
        EpistemicState::Uncertainty,
        EpistemicState::ConditionalAssumption,
    ] {
        let mut command = record(state, vec![citation(20, 1)]);
        command.form = ContributionForm::Opinion;
        command.condition = Some(r(5, 1));
        assert!(decide_record(&ClaimState::default(), command).is_ok());
    }
}

#[test]
fn a_version_0_citation_is_an_invalid_reference() {
    assert_eq!(
        decide_record(
            &ClaimState::default(),
            record(
                EpistemicState::Uncertainty,
                vec![citation(20, 1), citation(21, 0)]
            ),
        ),
        Err(ClaimError::InvalidContentReference)
    );
    let state = recorded_claim(Vec::new());
    assert_eq!(
        decide_review(
            &state,
            review(EpistemicState::Uncertainty, Some(vec![citation(20, 0)]))
        ),
        Err(ClaimError::InvalidContentReference)
    );
}

#[test]
fn a_citation_is_never_evidence_for_a_verified_fact() {
    // Recording: a review result and citations, no readable evidence.
    let mut command = record(EpistemicState::VerifiedFact, vec![citation(20, 1)]);
    command.review_result = Some(r(7, 1));
    assert_eq!(
        decide_record(&ClaimState::default(), command.clone()),
        Err(ClaimError::EvidenceRequired)
    );
    // The same with readable evidence records, citations untouched.
    command.evidence = vec![MaterialCitation {
        material_id: id(9),
        version: 1,
    }];
    let event = decide_record(&ClaimState::default(), command).expect("verified");
    assert_eq!(event.interprets, Some(vec![citation(20, 1)]));
    assert_eq!(event.evidence.len(), 1);
    // Reviewing: citations only, kept or replaced, are not evidence either.
    let state = recorded_claim(vec![citation(20, 1)]);
    for interprets in [None, Some(vec![citation(21, 1)])] {
        assert_eq!(
            decide_review(&state, review(EpistemicState::VerifiedFact, interprets)),
            Err(ClaimError::EvidenceRequired)
        );
    }
}

#[test]
fn a_review_keeps_replaces_or_clears_the_citations() {
    let mut state = recorded_claim(vec![citation(20, 1)]);
    // No citations in the review: kept, and the event carries no key.
    let keep = decide_review(&state, review(EpistemicState::Uncertainty, None)).expect("keep");
    assert_eq!(keep.interprets, None);
    claim::evolve(&mut state, &DomainEvent::ClaimReviewed(keep.clone()));
    assert_eq!(current(&state), Some(vec![citation(20, 1)]));
    // A list replaces them.
    let replace = decide_review(
        &state,
        review(
            EpistemicState::Uncertainty,
            Some(vec![citation(21, 1), citation(22, 1)]),
        ),
    )
    .expect("replace");
    claim::evolve(&mut state, &DomainEvent::ClaimReviewed(replace.clone()));
    assert_eq!(
        current(&state),
        Some(vec![citation(21, 1), citation(22, 1)])
    );
    // An empty list clears them; the event keeps the present-empty list.
    let clear = decide_review(
        &state,
        review(EpistemicState::Uncertainty, Some(Vec::new())),
    )
    .expect("clear");
    assert_eq!(clear.interprets, Some(Vec::new()));
    claim::evolve(&mut state, &DomainEvent::ClaimReviewed(clear.clone()));
    assert_eq!(current(&state), None);
    // A later review without citations keeps none.
    let after = decide_review(&state, review(EpistemicState::IfPremise, None)).expect("after");
    claim::evolve(&mut state, &DomainEvent::ClaimReviewed(after.clone()));
    assert_eq!(current(&state), None);
    // A review can cite a claim that cited nothing before.
    let cite_again = decide_review(
        &state,
        review(EpistemicState::IfPremise, Some(vec![citation(20, 1)])),
    )
    .expect("cite again");
    claim::evolve(&mut state, &DomainEvent::ClaimReviewed(cite_again.clone()));
    assert_eq!(current(&state), Some(vec![citation(20, 1)]));
    // Replay from the events gives the same state.
    let mut replayed = recorded_claim(vec![citation(20, 1)]);
    for event in [keep, replace, clear, after, cite_again] {
        claim::evolve(&mut replayed, &DomainEvent::ClaimReviewed(event));
    }
    assert_eq!(replayed, state);
}

#[test]
fn another_claims_review_leaves_the_citations_alone() {
    let mut state = recorded_claim(vec![citation(20, 1)]);
    let mut other = decide_review(
        &state,
        review(EpistemicState::Uncertainty, Some(Vec::new())),
    )
    .expect("review");
    other.claim_id = id(99);
    claim::evolve(&mut state, &DomainEvent::ClaimReviewed(other));
    assert_eq!(current(&state), Some(vec![citation(20, 1)]));
}
