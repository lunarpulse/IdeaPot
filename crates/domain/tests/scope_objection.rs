// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Participation scope objections: goldens, the raise/judge decision tables,
//! required parties, every status branch and the stream fold.
use ideapot_domain::{
    access::TopicAccessFacts,
    agreement::{decision_stream_id, official_stream_id},
    canonicalize,
    cause::{valid_context_change, ChangeCause, ChangeCauseKind, ChangeTarget},
    execution::execution_stream_id,
    topic::{scope_objection::*, ContentRef, TopicContextAdvanced},
    DomainEvent,
};
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::de::IgnoredAny;
use std::collections::{BTreeMap, BTreeSet};

const TOPIC: Uuid = Uuid::from_u128(1);
/// The topic owner, a related member.
const O: Uuid = Uuid::from_u128(11);
/// A related member.
const B: Uuid = Uuid::from_u128(12);
/// A current member who is not related (the usual objector).
const C: Uuid = Uuid::from_u128(13);
/// Another current member who is not related.
const D: Uuid = Uuid::from_u128(14);
/// Not a member.
const E: Uuid = Uuid::from_u128(15);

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

use ideapot_domain::topic::scope_objection::ScopeJudgment::{Accept, Reject};

/// One topic: owner O and B related, C and D members only, E an outsider.
struct Fx {
    facts: TopicAccessFacts,
    owner: Uuid,
    state: ScopeObjectionsState,
    next: u128,
}

impl Fx {
    fn new() -> Self {
        Self {
            facts: TopicAccessFacts {
                topic_id: TOPIC,
                members: [O, B, C, D].into(),
                related: [O, B].into(),
                version: 7,
            },
            owner: O,
            state: ScopeObjectionsState::default(),
            next: 1000,
        }
    }

    fn fresh(&mut self) -> Uuid {
        self.next += 1;
        id(self.next)
    }

    fn apply(&mut self, event_id: Uuid, event: &ScopeObjectionEvent) {
        evolve(&mut self.state, event_id, event).expect("in-order objection event");
    }

    fn raise_command(&mut self, objector: Uuid) -> RaiseScopeObjection {
        RaiseScopeObjection {
            topic_id: TOPIC,
            objection_id: self.fresh(),
            objector,
            judgment_id: self.fresh(),
            impact: r(500, 1),
            reason: r(501, 1),
        }
    }

    fn raise(&mut self, objector: Uuid) -> Result<u64, ScopeObjectionError> {
        let command = self.raise_command(objector);
        let judgment_id = command.judgment_id;
        let events = decide_raise(&self.facts, &self.state, command)?;
        let raised_id = self.fresh();
        self.apply(raised_id, &events[0]);
        self.apply(judgment_id, &events[1]);
        Ok(events[0].objection())
    }

    fn judge_command(
        &mut self,
        objection: u64,
        party: Uuid,
        judgment: ScopeJudgment,
    ) -> JudgeScopeObjection {
        JudgeScopeObjection {
            topic_id: TOPIC,
            topic_version: self.facts.version,
            objection,
            version: self
                .state
                .record(objection)
                .map_or(0, |record| record.version),
            party,
            judgment_id: self.fresh(),
            judgment,
            reason: r(600, 1),
        }
    }

    fn judge(
        &mut self,
        objection: u64,
        party: Uuid,
        judgment: ScopeJudgment,
    ) -> Result<Vec<ScopeObjectionEvent>, ScopeObjectionError> {
        let command = self.judge_command(objection, party, judgment);
        self.decide(command)
    }

    fn decide(
        &mut self,
        command: JudgeScopeObjection,
    ) -> Result<Vec<ScopeObjectionEvent>, ScopeObjectionError> {
        let judgment_id = command.judgment_id;
        let events = decide_judge(&self.facts, self.owner, &self.state, command)?;
        self.apply(judgment_id, &events[0]);
        if let Some(resolved) = events.get(1) {
            let resolved_id = self.fresh();
            self.apply(resolved_id, resolved);
        }
        Ok(events)
    }

    fn record(&self, objection: u64) -> &ObjectionRecord {
        self.state.record(objection).expect("objection")
    }

    fn required(&self, objection: u64) -> RequiredParties {
        required_parties(
            self.owner,
            self.record(objection).raised.objector,
            &self.facts,
        )
    }

    fn status(&self, objection: u64) -> ObjectionStatus {
        objection_status(
            self.record(objection),
            &self.required(objection),
            &self.facts,
        )
    }

    fn judgment_id(&self, objection: u64, party: Uuid) -> Uuid {
        self.record(objection)
            .latest_judgment(party)
            .expect("judgment")
            .0
    }

    /// A CLI removal: membership and relatedness go, the topic version moves.
    fn remove(&mut self, member: Uuid) {
        self.facts.members.remove(&member);
        self.facts.related.remove(&member);
        self.facts.version += 1;
    }

    /// A CLI relate of a current member; the topic version moves.
    fn relate(&mut self, member: Uuid) {
        self.facts.members.insert(member);
        self.facts.related.insert(member);
        self.facts.version += 1;
    }
}

fn resolution(events: &[ScopeObjectionEvent]) -> Option<&ScopeObjectionResolved> {
    events.iter().find_map(|event| match event {
        ScopeObjectionEvent::ScopeObjectionResolved(resolved) => Some(resolved),
        _ => None,
    })
}

// ── Goldens and wire shape ───────────────────────────────────────────────────

fn golden_events() -> Vec<(&'static str, DomainEvent, &'static str)> {
    vec![
        (
            "topic_scope_objection_raised",
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionRaised(
                ScopeObjectionRaised {
                    objection: 1,
                    objection_id: id(2),
                    topic_id: id(1),
                    topic_version: 7,
                    objector: id(4),
                    impact: r(5, 1),
                    reason: r(6, 1),
                },
            )),
            include_str!("golden/topic_scope_objection_raised.canonical.hex"),
        ),
        (
            "topic_scope_objection_judged",
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionJudged(
                ScopeObjectionJudged {
                    objection: 1,
                    topic_id: id(1),
                    topic_version: 7,
                    party: id(3),
                    judgment: Accept,
                    reason: r(8, 1),
                },
            )),
            include_str!("golden/topic_scope_objection_judged.canonical.hex"),
        ),
        (
            "topic_scope_objection_resolved",
            DomainEvent::ScopeObjection(ScopeObjectionEvent::ScopeObjectionResolved(
                ScopeObjectionResolved {
                    objection: 1,
                    topic_id: id(1),
                    topic_version: 7,
                    outcome: ScopeOutcome::Accepted,
                    judgments: vec![
                        ScopeJudgmentRef {
                            party: id(3),
                            judgment_id: id(9),
                        },
                        ScopeJudgmentRef {
                            party: id(4),
                            judgment_id: id(10),
                        },
                    ],
                },
            )),
            include_str!("golden/topic_scope_objection_resolved.canonical.hex"),
        ),
    ]
}

fn scope_cause() -> ChangeCause {
    ChangeCause {
        kind: ChangeCauseKind::ParticipationScopeAccepted,
        target: ChangeTarget::ScopeObjection { id: id(2) },
        event_id: id(11),
    }
}

#[test]
fn scope_objection_events_replay_static_canonical_goldens() {
    for (name, event, expected) in golden_events() {
        assert_eq!(
            encode_hex(&event),
            expected.trim(),
            "canonical golden mismatch for {name}.canonical.hex"
        );
    }
    let advanced = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: id(1),
        material_id: None,
        material_version: None,
        cause: Some(scope_cause()),
        advanced_by: id(3),
    });
    assert_eq!(
        encode_hex(&advanced),
        include_str!("golden/topic_context_advanced_participation_scope.canonical.hex").trim(),
        "canonical golden mismatch for topic_context_advanced_participation_scope"
    );
}

#[test]
fn the_domain_event_nests_the_scope_objection_event_under_its_own_key() {
    for (name, event, _) in golden_events() {
        let DomainEvent::ScopeObjection(inner) = &event else {
            panic!("scope objection golden {name}");
        };
        let mut encoder = CanonicalEncoder::new();
        encoder.begin_map();
        encoder.field("ScopeObjection", inner);
        encoder.finish_map();
        assert_eq!(
            canonicalize(&event),
            encoder.finish(),
            "nested canonical shape for {name}"
        );
        assert_eq!(inner.topic_id(), id(1));
        assert_eq!(inner.objection(), 1);
    }
}

#[test]
fn canonical_keys_sit_in_name_order_with_the_event_type() {
    let expected: [&[&str]; 3] = [
        &[
            "event_type",
            "impact",
            "objection",
            "objection_id",
            "objector",
            "reason",
            "topic_id",
            "topic_version",
        ],
        &[
            "event_type",
            "judgment",
            "objection",
            "party",
            "reason",
            "topic_id",
            "topic_version",
        ],
        &[
            "event_type",
            "judgments",
            "objection",
            "outcome",
            "topic_id",
            "topic_version",
        ],
    ];
    for ((name, event, _), keys) in golden_events().into_iter().zip(expected) {
        let DomainEvent::ScopeObjection(inner) = &event else {
            panic!("scope objection golden {name}");
        };
        let bytes = canonicalize(inner);
        let positions: Vec<usize> = keys
            .iter()
            .map(|key| {
                // Length-prefixed keys: the 8-byte big-endian length then the name.
                let mut needle = (key.len() as u64).to_be_bytes().to_vec();
                needle.extend_from_slice(key.as_bytes());
                bytes
                    .as_bytes()
                    .windows(needle.len())
                    .position(|window| window == needle.as_slice())
                    .unwrap_or(usize::MAX)
            })
            .collect();
        assert!(
            positions.windows(2).all(|pair| pair[0] < pair[1]),
            "{name} {positions:?}"
        );
        // The top-level map has exactly these keys.
        assert_eq!(
            &bytes.as_bytes()[2..10],
            &(keys.len() as u64).to_be_bytes(),
            "{name} key count"
        );
    }
}

#[test]
fn serde_is_externally_tagged_with_the_canonical_payload_keys() -> Result<(), serde_json::Error> {
    let canonical_keys: [&[&str]; 3] = [
        &[
            "impact",
            "objection",
            "objection_id",
            "objector",
            "reason",
            "topic_id",
            "topic_version",
        ],
        &[
            "judgment",
            "objection",
            "party",
            "reason",
            "topic_id",
            "topic_version",
        ],
        &[
            "judgments",
            "objection",
            "outcome",
            "topic_id",
            "topic_version",
        ],
    ];
    let arms = [
        "ScopeObjectionRaised",
        "ScopeObjectionJudged",
        "ScopeObjectionResolved",
    ];
    for (((_, event, _), keys), arm) in golden_events().into_iter().zip(canonical_keys).zip(arms) {
        let DomainEvent::ScopeObjection(inner) = event else {
            panic!("scope objection golden");
        };
        let json = serde_json::to_string(&inner)?;
        let outer: BTreeMap<String, BTreeMap<String, IgnoredAny>> = serde_json::from_str(&json)?;
        assert_eq!(
            outer.keys().map(String::as_str).collect::<Vec<_>>(),
            vec![arm]
        );
        let payload: Vec<&str> = outer[arm].keys().map(String::as_str).collect();
        assert_eq!(payload, keys, "{arm} payload keys");
        let round: ScopeObjectionEvent = serde_json::from_str(&json)?;
        assert_eq!(round, inner);
    }
    assert_eq!(serde_json::to_string(&Accept)?, r#""Accept""#);
    assert_eq!(
        serde_json::to_string(&ScopeOutcome::Rejected)?,
        r#""Rejected""#
    );
    assert_eq!(encode_hex(&Reject), "0165000000000000000652656a656374");
    assert_eq!(
        encode_hex(&ScopeOutcome::Accepted),
        "016500000000000000084163636570746564"
    );
    Ok(())
}

#[test]
fn participation_cause_tags_are_frozen_and_additive() -> Result<(), serde_json::Error> {
    assert_eq!(
        encode_hex(&ChangeCauseKind::ParticipationScopeAccepted),
        "0165000000000000001a50617274696369706174696f6e53636f70654163636570746564"
    );
    assert_eq!(
        encode_hex(&ChangeTarget::ScopeObjection { id: id(2) }),
        "016d000000000000000200000000000000026964000000000000002e0173000000000000002430303030303030302d303030302d303030302d303030302d30303030303030303030303200000000000000046b696e6400000000000000180173000000000000000e53636f70654f626a656374696f6e"
    );
    // Existing tags keep their bytes.
    assert_eq!(
        encode_hex(&ChangeCauseKind::PremiseChanged),
        "0165000000000000000e5072656d6973654368616e676564"
    );
    assert_eq!(
        serde_json::to_string(&ChangeCauseKind::ParticipationScopeAccepted)?,
        r#""ParticipationScopeAccepted""#
    );
    assert_eq!(
        serde_json::to_string(&ChangeTarget::ScopeObjection { id: id(2) })?,
        format!(r#"{{"ScopeObjection":{{"id":"{}"}}}}"#, id(2))
    );
    let cause = scope_cause();
    let round: ChangeCause = serde_json::from_str(&serde_json::to_string(&cause)?)?;
    assert_eq!(round, cause);
    Ok(())
}

#[test]
fn the_objection_stream_is_frozen_and_apart_from_every_other_topic_stream() {
    let stream = scope_objection_stream_id(TOPIC);
    assert_eq!(stream.to_string(), "588ec7fd-d276-59a9-bbd0-5c7e12b27079");
    assert_eq!(stream, scope_objection_stream_id(TOPIC));
    assert_ne!(stream, scope_objection_stream_id(id(2)));
    for other in [
        TOPIC,
        decision_stream_id(TOPIC),
        official_stream_id(TOPIC),
        execution_stream_id(TOPIC),
    ] {
        assert_ne!(stream, other);
    }
}

// ── Cause validation matrix ─────────────────────────────────────────────────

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
    ];
    let targets = [
        ChangeTarget::Material { id: id(2) },
        ChangeTarget::Claim { id: id(2) },
        ChangeTarget::Invariant { id: id(2) },
        ChangeTarget::Decision { id: id(2) },
        ChangeTarget::ScopeObjection { id: id(2) },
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

// ── Required parties ─────────────────────────────────────────────────────────

#[test]
fn required_parties_are_the_member_owner_the_member_objector_and_every_related_member() {
    let fx = Fx::new();
    // Owner related.
    let required = required_parties(O, C, &fx.facts);
    assert_eq!(
        required,
        RequiredParties {
            owner_is_member: true,
            objector_is_member: true,
            parties: [O, B, C].into(),
        }
    );
    // Owner a member but not related: still a party.
    let mut facts = fx.facts.clone();
    facts.related.remove(&O);
    let required = required_parties(O, C, &facts);
    assert_eq!(required.parties, [O, B, C].into());
    assert!(required.owner_is_member);
    // Owner not a member: not a party.
    let mut facts = fx.facts.clone();
    facts.members.remove(&O);
    facts.related.remove(&O);
    let required = required_parties(O, C, &facts);
    assert!(!required.owner_is_member);
    assert_eq!(required.parties, [B, C].into());
    // Objector not a member.
    let mut facts = fx.facts.clone();
    facts.members.remove(&C);
    let required = required_parties(O, C, &facts);
    assert!(!required.objector_is_member);
    assert_eq!(required.parties, [O, B].into());
    // The owner is the objector: one party for both roles.
    let mut facts = fx.facts.clone();
    facts.related = [B].into();
    let required = required_parties(O, O, &facts);
    assert_eq!(required.parties, [O, B].into());
    facts.related.clear();
    assert_eq!(required_parties(O, O, &facts).parties, [O].into());
    // A related id that is no longer a member never counts.
    let mut facts = fx.facts.clone();
    facts.related.insert(E);
    assert_eq!(required_parties(O, C, &facts).parties, [O, B, C].into());
}

// ── Raise ───────────────────────────────────────────────────────────────────

#[test]
fn raising_records_the_objection_and_the_objectors_own_accept_without_deciding() {
    let fx = Fx::new();
    let events = decide_raise(
        &fx.facts,
        &fx.state,
        RaiseScopeObjection {
            topic_id: TOPIC,
            objection_id: id(2),
            objector: C,
            judgment_id: id(3),
            impact: r(5, 1),
            reason: r(6, 1),
        },
    )
    .expect("raise");
    assert_eq!(
        events,
        [
            ScopeObjectionEvent::ScopeObjectionRaised(ScopeObjectionRaised {
                objection: 1,
                objection_id: id(2),
                topic_id: TOPIC,
                topic_version: 7,
                objector: C,
                impact: r(5, 1),
                reason: r(6, 1),
            }),
            ScopeObjectionEvent::ScopeObjectionJudged(ScopeObjectionJudged {
                objection: 1,
                topic_id: TOPIC,
                topic_version: 7,
                party: C,
                judgment: Accept,
                reason: r(6, 1),
            }),
        ]
    );
}

#[test]
fn raise_checks_membership_relatedness_open_objections_references_then_numbers() {
    let mut fx = Fx::new();
    let bad = |mut command: RaiseScopeObjection| {
        command.impact = r(500, 0);
        command
    };
    // 1. Not a current member (or another topic's facts).
    let command = bad(fx.raise_command(E));
    assert_eq!(
        decide_raise(&fx.facts, &fx.state, command),
        Err(ScopeObjectionError::NotMember)
    );
    let mut command = fx.raise_command(C);
    command.topic_id = id(2);
    assert_eq!(
        decide_raise(&fx.facts, &fx.state, command),
        Err(ScopeObjectionError::NotMember)
    );
    // 2. Already related (the owner included).
    for related in [O, B] {
        let command = bad(fx.raise_command(related));
        assert_eq!(
            decide_raise(&fx.facts, &fx.state, command),
            Err(ScopeObjectionError::AlreadyRelated)
        );
    }
    // 4. Content references need a positive version.
    let command = bad(fx.raise_command(C));
    assert_eq!(
        decide_raise(&fx.facts, &fx.state, command),
        Err(ScopeObjectionError::InvalidContentReference)
    );
    let mut command = fx.raise_command(C);
    command.reason = r(501, 0);
    assert_eq!(
        decide_raise(&fx.facts, &fx.state, command),
        Err(ScopeObjectionError::InvalidContentReference)
    );
    // 5. Numbers follow the stream.
    assert_eq!(fx.raise(C), Ok(1));
    // 3. One open objection per person, checked before references.
    let command = bad(fx.raise_command(C));
    assert_eq!(
        decide_raise(&fx.facts, &fx.state, command),
        Err(ScopeObjectionError::AlreadyOpen)
    );
    // Another member's open objection does not block anyone else.
    assert_eq!(fx.raise(D), Ok(2));
    assert_eq!(fx.state.objections.len(), 2);
    assert_eq!(fx.state.version, 4);
    assert!(fx.state.open_objection_of(C, &fx.facts).is_some());
    assert!(fx.state.open_objection_of(B, &fx.facts).is_none());
}

#[test]
fn a_decided_objection_can_be_raised_again_under_a_new_number() {
    let mut fx = Fx::new();
    assert_eq!(fx.raise(C), Ok(1));
    fx.judge(1, O, Reject).expect("owner");
    fx.judge(1, B, Reject).expect("related");
    let events = fx.judge(1, C, Reject).expect("objector");
    assert_eq!(
        resolution(&events).map(|resolved| resolved.outcome),
        Some(ScopeOutcome::Rejected)
    );
    assert!(fx.state.open_objection_of(C, &fx.facts).is_none());
    assert_eq!(fx.raise(C), Ok(2));
    assert_eq!(fx.status(2), ObjectionStatus::Reviewing);
    assert_eq!(fx.status(1), ObjectionStatus::Rejected);
}

#[test]
fn raising_never_decides_even_without_related_members_or_as_the_owner() {
    // No related members: owner and objector are the two parties.
    let mut fx = Fx::new();
    fx.facts.related.clear();
    assert_eq!(fx.raise(C), Ok(1));
    assert_eq!(fx.status(1), ObjectionStatus::Reviewing);
    assert!(fx.record(1).resolution.is_none());
    // The owner objects while nobody is related: a single party cannot decide.
    let mut fx = Fx::new();
    fx.facts.related.clear();
    assert_eq!(fx.raise(O), Ok(1));
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::TooFewParties)
    );
    // And the owner's restated Accept still decides nothing.
    let events = fx.judge(1, O, Accept).expect("restate");
    assert_eq!(events.len(), 1);
    // The non-related owner objecting with a related member: B decides with O.
    let mut fx = Fx::new();
    fx.facts.related = [B].into();
    assert_eq!(fx.raise(O), Ok(1));
    assert_eq!(fx.status(1), ObjectionStatus::Reviewing);
    let events = fx.judge(1, B, Accept).expect("related");
    assert_eq!(
        resolution(&events).map(|resolved| resolved.judgments.len()),
        Some(2)
    );
}

// ── Judge ───────────────────────────────────────────────────────────────────

#[test]
fn judge_checks_number_party_version_resolution_supersession_then_references() {
    let mut fx = Fx::new();
    assert_eq!(fx.raise(C), Ok(1));
    let stale_and_bad = |mut command: JudgeScopeObjection| {
        command.version = 99;
        command.reason = r(600, 0);
        command
    };
    // 1. No such objection, before the party check.
    for number in [0, 2] {
        let command = stale_and_bad(fx.judge_command(number, E, Accept));
        assert_eq!(
            decide_judge(&fx.facts, O, &fx.state, command),
            Err(ScopeObjectionError::NoSuchObjection)
        );
    }
    let mut command = fx.judge_command(1, O, Accept);
    command.topic_id = id(2);
    assert_eq!(
        decide_judge(&fx.facts, O, &fx.state, command),
        Err(ScopeObjectionError::NoSuchObjection)
    );
    // 2. Not a required party (a non-related member, an outsider).
    for outsider in [D, E] {
        let command = stale_and_bad(fx.judge_command(1, outsider, Accept));
        assert_eq!(
            decide_judge(&fx.facts, O, &fx.state, command),
            Err(ScopeObjectionError::NotParty)
        );
    }
    // 3. A stale screen.
    let command = stale_and_bad(fx.judge_command(1, O, Accept));
    assert_eq!(
        decide_judge(&fx.facts, O, &fx.state, command),
        Err(ScopeObjectionError::Conflict)
    );
    // 6. Content references need a positive version.
    let mut command = fx.judge_command(1, O, Accept);
    command.reason = r(600, 0);
    assert_eq!(
        decide_judge(&fx.facts, O, &fx.state, command),
        Err(ScopeObjectionError::InvalidContentReference)
    );
    // 5. The objector became related another way: superseded, before references.
    let mut superseded = Fx::new();
    superseded.raise(C).expect("raise");
    superseded.relate(C);
    assert_eq!(superseded.status(1), ObjectionStatus::Superseded);
    let mut command = superseded.judge_command(1, O, Accept);
    command.reason = r(600, 0);
    assert_eq!(
        decide_judge(&superseded.facts, O, &superseded.state, command),
        Err(ScopeObjectionError::Superseded)
    );
    assert!(superseded
        .state
        .open_objection_of(C, &superseded.facts)
        .is_none());
    // 4. Decided: the version check still comes first.
    fx.judge(1, O, Accept).expect("owner");
    fx.judge(1, B, Accept).expect("related");
    assert_eq!(fx.status(1), ObjectionStatus::Accepted);
    let stale = stale_and_bad(fx.judge_command(1, O, Reject));
    assert_eq!(
        decide_judge(&fx.facts, O, &fx.state, stale),
        Err(ScopeObjectionError::Conflict)
    );
    let current = fx.judge_command(1, O, Reject);
    assert_eq!(
        decide_judge(&fx.facts, O, &fx.state, current),
        Err(ScopeObjectionError::Resolved)
    );
}

#[test]
fn only_the_last_same_judgment_resolves_with_every_party_and_latest_judgment() {
    let mut fx = Fx::new();
    assert_eq!(fx.raise(C), Ok(1));
    assert_eq!(fx.record(1).version, 2);
    // The owner accepts: one of the two others missing.
    let events = fx.judge(1, O, Accept).expect("owner");
    assert_eq!(events.len(), 1);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::Missing)
    );
    assert_eq!(fx.record(1).stated_count(&fx.required(1)), 2);
    // B rejects: the parties differ.
    let events = fx.judge(1, B, Reject).expect("related");
    assert_eq!(events.len(), 1);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::Differ)
    );
    // B changes to Accept at a later topic version: decided, accepted.
    fx.facts.version = 9;
    let command = fx.judge_command(1, B, Accept);
    let judgment_id = command.judgment_id;
    let events = fx.decide(command).expect("related again");
    assert_eq!(events.len(), 2);
    assert_eq!(
        events[0],
        ScopeObjectionEvent::ScopeObjectionJudged(ScopeObjectionJudged {
            objection: 1,
            topic_id: TOPIC,
            topic_version: 9,
            party: B,
            judgment: Accept,
            reason: r(600, 1),
        })
    );
    assert_eq!(
        resolution(&events),
        Some(&ScopeObjectionResolved {
            objection: 1,
            topic_id: TOPIC,
            topic_version: 9,
            outcome: ScopeOutcome::Accepted,
            // Party order, each party's latest judgment, the new one by its id.
            judgments: vec![
                ScopeJudgmentRef {
                    party: O,
                    judgment_id: fx.judgment_id(1, O),
                },
                ScopeJudgmentRef {
                    party: B,
                    judgment_id,
                },
                ScopeJudgmentRef {
                    party: C,
                    judgment_id: fx.judgment_id(1, C),
                },
            ],
        })
    );
    assert_eq!(fx.status(1), ObjectionStatus::Accepted);
    assert_eq!(fx.record(1).version, 6);
    assert_eq!(fx.state.version, 6);
}

#[test]
fn every_party_rejecting_decides_a_rejection_and_one_accept_keeps_it_unresolved() {
    let mut fx = Fx::new();
    fx.raise(C).expect("raise");
    fx.judge(1, O, Reject).expect("owner");
    fx.judge(1, B, Reject).expect("related");
    // The objector's own Accept still stands.
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::Differ)
    );
    let events = fx.judge(1, C, Reject).expect("objector");
    let resolved = resolution(&events).expect("rejected");
    assert_eq!(resolved.outcome, ScopeOutcome::Rejected);
    assert_eq!(
        resolved
            .judgments
            .iter()
            .map(|judgment| judgment.party)
            .collect::<Vec<_>>(),
        vec![O, B, C]
    );
    assert_eq!(fx.status(1), ObjectionStatus::Rejected);
}

#[test]
fn restating_counts_only_the_latest_judgment_of_each_party() {
    let mut fx = Fx::new();
    fx.raise(C).expect("raise");
    fx.judge(1, O, Reject).expect("owner");
    fx.judge(1, O, Accept).expect("owner changes");
    // Restating the same judgment is allowed and never decides on its own.
    let events = fx.judge(1, O, Accept).expect("owner restates");
    assert_eq!(events.len(), 1);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::Missing)
    );
    let owner_latest = fx.judgment_id(1, O);
    assert_eq!(
        fx.record(1).last_judgment().map(|(id, _)| *id),
        Some(owner_latest)
    );
    let events = fx.judge(1, B, Accept).expect("related");
    let resolved = resolution(&events).expect("accepted");
    assert_eq!(resolved.judgments[0].judgment_id, owner_latest);
    // The objector moving to Reject is the only way to step back.
    let mut fx = Fx::new();
    fx.raise(C).expect("raise");
    fx.judge(1, C, Reject).expect("objector steps back");
    assert_eq!(fx.status(1), ObjectionStatus::Reviewing);
    fx.judge(1, O, Reject).expect("owner");
    let events = fx.judge(1, B, Reject).expect("related");
    assert_eq!(
        resolution(&events).map(|resolved| resolved.outcome),
        Some(ScopeOutcome::Rejected)
    );
}

#[test]
fn topic_version_changes_never_invalidate_judgments() {
    let mut fx = Fx::new();
    fx.raise(C).expect("raise");
    fx.judge(1, O, Accept).expect("owner at v7");
    fx.facts.version = 12;
    let events = fx.judge(1, B, Accept).expect("related at v12");
    let resolved = resolution(&events).expect("accepted");
    assert_eq!(resolved.topic_version, 12);
    assert_eq!(resolved.judgments.len(), 3);
    let raised_at = fx.record(1).raised.topic_version;
    assert_eq!(raised_at, 7);
}

#[test]
fn party_changes_are_recomputed_and_removal_alone_never_decides() {
    // A related member added while open must also judge.
    let mut fx = Fx::new();
    fx.raise(C).expect("raise");
    fx.judge(1, O, Accept).expect("owner");
    fx.relate(D);
    assert_eq!(fx.required(1).parties, [O, B, C, D].into());
    let events = fx.judge(1, B, Accept).expect("related");
    assert_eq!(events.len(), 1);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::Missing)
    );
    let events = fx.judge(1, D, Accept).expect("new related member");
    assert_eq!(
        resolution(&events).map(|resolved| resolved.judgments.len()),
        Some(4)
    );

    // A removed dissenter leaves the same judgment without a decision.
    let mut fx = Fx::new();
    fx.raise(C).expect("raise");
    fx.judge(1, O, Accept).expect("owner");
    fx.judge(1, B, Reject).expect("related");
    fx.remove(B);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::PartiesChanged)
    );
    assert!(fx.record(1).resolution.is_none());
    assert_eq!(fx.required(1).parties, [O, C].into());
    let command = fx.judge_command(1, B, Accept);
    assert_eq!(
        decide_judge(&fx.facts, O, &fx.state, command),
        Err(ScopeObjectionError::NotParty)
    );
    // One remaining party restating decides it, with the current parties only.
    let events = fx.judge(1, O, Accept).expect("owner restates");
    let resolved = resolution(&events).expect("accepted");
    assert_eq!(
        resolved
            .judgments
            .iter()
            .map(|judgment| judgment.party)
            .collect::<Vec<_>>(),
        vec![O, C]
    );
}

#[test]
fn an_absent_owner_or_objector_blocks_every_decision() {
    // Owner removed: B and C agree, nothing is decided.
    let mut fx = Fx::new();
    fx.raise(C).expect("raise");
    fx.remove(O);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::OwnerNotMember)
    );
    let events = fx.judge(1, B, Accept).expect("related");
    assert_eq!(events.len(), 1);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::OwnerNotMember)
    );
    let command = fx.judge_command(1, O, Accept);
    assert_eq!(
        decide_judge(&fx.facts, O, &fx.state, command),
        Err(ScopeObjectionError::NotParty)
    );
    // Objector removed too: the owner reason comes first.
    fx.remove(C);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::OwnerNotMember)
    );

    // Objector removed: O and B agree, nothing is decided.
    let mut fx = Fx::new();
    fx.raise(C).expect("raise");
    fx.remove(C);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::ObjectorNotMember)
    );
    fx.judge(1, O, Accept).expect("owner");
    let events = fx.judge(1, B, Accept).expect("related");
    assert_eq!(events.len(), 1);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::ObjectorNotMember)
    );
}

#[test]
fn every_status_branch_and_its_precedence() {
    // Reviewing: only the objector judged.
    let mut fx = Fx::new();
    fx.raise(C).expect("raise");
    assert_eq!(fx.status(1), ObjectionStatus::Reviewing);
    assert!(fx.status(1).is_open());
    // Missing with another party stated.
    fx.judge(1, O, Accept).expect("owner");
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::Missing)
    );
    // Differ wins over Missing once a party is added.
    fx.judge(1, B, Reject).expect("related");
    fx.relate(D);
    assert_eq!(
        fx.status(1),
        ObjectionStatus::Unresolved(ScopePending::Differ)
    );
    // TooFewParties: the owner objecting alone is the single party.
    let mut few = Fx::new();
    few.facts.related.clear();
    few.raise(O).expect("raise");
    assert_eq!(
        few.status(1),
        ObjectionStatus::Unresolved(ScopePending::TooFewParties)
    );
    // ObjectorNotMember wins over TooFewParties; OwnerNotMember over both.
    let mut absent = Fx::new();
    absent.facts.related = [B].into();
    absent.raise(C).expect("raise");
    absent.judge(1, O, Accept).expect("owner");
    absent.judge(1, B, Reject).expect("related");
    absent.remove(B);
    assert_eq!(
        absent.status(1),
        ObjectionStatus::Unresolved(ScopePending::PartiesChanged)
    );
    absent.remove(C);
    assert_eq!(
        absent.status(1),
        ObjectionStatus::Unresolved(ScopePending::ObjectorNotMember)
    );
    absent.remove(O);
    assert_eq!(
        absent.status(1),
        ObjectionStatus::Unresolved(ScopePending::OwnerNotMember)
    );
    // Superseded is computed, final outcomes are recorded.
    let mut superseded = Fx::new();
    superseded.raise(C).expect("raise");
    superseded.relate(C);
    assert_eq!(superseded.status(1), ObjectionStatus::Superseded);
    assert!(!superseded.status(1).is_open());
    let mut decided = Fx::new();
    decided.raise(C).expect("raise");
    decided.judge(1, O, Accept).expect("owner");
    decided.judge(1, B, Accept).expect("related");
    assert_eq!(decided.status(1), ObjectionStatus::Accepted);
    // Once decided, later facts (the objector now related) never change it.
    decided.relate(C);
    decided.remove(B);
    assert_eq!(decided.status(1), ObjectionStatus::Accepted);
    assert!(!ObjectionStatus::Accepted.is_open());
    assert!(!ObjectionStatus::Rejected.is_open());
    assert!(ObjectionStatus::Unresolved(ScopePending::Missing).is_open());
}

// ── Stream fold ─────────────────────────────────────────────────────────────

fn raised(objection: u64, topic_id: Uuid) -> ScopeObjectionEvent {
    ScopeObjectionEvent::ScopeObjectionRaised(ScopeObjectionRaised {
        objection,
        objection_id: id(100 + u128::from(objection)),
        topic_id,
        topic_version: 7,
        objector: C,
        impact: r(5, 1),
        reason: r(6, 1),
    })
}

fn judged(objection: u64, topic_id: Uuid) -> ScopeObjectionEvent {
    ScopeObjectionEvent::ScopeObjectionJudged(ScopeObjectionJudged {
        objection,
        topic_id,
        topic_version: 7,
        party: O,
        judgment: Reject,
        reason: r(8, 1),
    })
}

fn resolved(objection: u64) -> ScopeObjectionEvent {
    ScopeObjectionEvent::ScopeObjectionResolved(ScopeObjectionResolved {
        objection,
        topic_id: TOPIC,
        topic_version: 7,
        outcome: ScopeOutcome::Rejected,
        judgments: Vec::new(),
    })
}

fn fold(events: &[ScopeObjectionEvent]) -> Result<ScopeObjectionsState, ScopeObjectionError> {
    let mut state = ScopeObjectionsState::default();
    for (index, event) in (0u128..).zip(events) {
        evolve(&mut state, id(900 + index), event)?;
    }
    Ok(state)
}

#[test]
fn the_fold_counts_stream_and_objection_versions_and_keeps_event_ids() {
    let state = fold(&[
        raised(1, TOPIC),
        judged(1, TOPIC),
        raised(2, TOPIC),
        resolved(1),
        judged(2, TOPIC),
    ])
    .expect("in order");
    assert_eq!(state.version, 5);
    let first = state.record(1).expect("first");
    assert_eq!(first.raised_event_id, id(900));
    assert_eq!(first.version, 3);
    assert_eq!(first.judgments.len(), 1);
    assert_eq!(first.judgments[0].0, id(901));
    assert_eq!(first.resolution.as_ref().map(|(id, _)| *id), Some(id(903)));
    let second = state.record(2).expect("second");
    assert_eq!(second.raised_event_id, id(902));
    assert_eq!(second.version, 2);
    assert!(state.record(0).is_none());
    assert!(state.record(3).is_none());
}

#[test]
fn the_fold_rejects_every_ordering_violation() {
    let violations: [&[ScopeObjectionEvent]; 7] = [
        // A number gap.
        &[raised(2, TOPIC)],
        &[raised(1, TOPIC), raised(1, TOPIC)],
        // A judgment of a missing objection.
        &[judged(1, TOPIC)],
        // A judgment after the resolution.
        &[raised(1, TOPIC), resolved(1), judged(1, TOPIC)],
        // A second resolution.
        &[raised(1, TOPIC), resolved(1), resolved(1)],
        // Another topic on this stream.
        &[raised(1, TOPIC), raised(2, id(2))],
        &[raised(1, TOPIC), judged(1, id(2))],
    ];
    for events in violations {
        assert_eq!(
            fold(events),
            Err(ScopeObjectionError::OutOfOrder),
            "{events:?}"
        );
    }
    // A failed event leaves the state untouched.
    let mut state = fold(&[raised(1, TOPIC)]).expect("raised");
    let before = state.clone();
    assert_eq!(
        evolve(&mut state, id(1), &raised(3, TOPIC)),
        Err(ScopeObjectionError::OutOfOrder)
    );
    assert_eq!(state, before);
}

#[test]
fn user_facing_errors_have_their_fixed_wording() {
    let cases = [
        (
            ScopeObjectionError::AlreadyRelated,
            "You are already a related member of this topic.",
        ),
        (
            ScopeObjectionError::AlreadyOpen,
            "You already have an open participation objection on this topic.",
        ),
        (
            ScopeObjectionError::NoSuchObjection,
            "There is no such participation objection.",
        ),
        (
            ScopeObjectionError::NotParty,
            "Only the topic owner, the objector and the related members judge a participation objection.",
        ),
        (
            ScopeObjectionError::Resolved,
            "This participation objection is already decided.",
        ),
        (
            ScopeObjectionError::Superseded,
            "The objector is already a related member; this objection no longer changes the participation scope.",
        ),
    ];
    for (error, text) in cases {
        assert_eq!(error.to_string(), text);
    }
    // Messages never carry identifiers.
    let all: BTreeSet<String> = [
        ScopeObjectionError::NotMember,
        ScopeObjectionError::InvalidContentReference,
        ScopeObjectionError::Conflict,
        ScopeObjectionError::OutOfOrder,
    ]
    .iter()
    .map(ToString::to_string)
    .collect();
    assert_eq!(all.len(), 4);
    assert!(all.iter().all(|text| !text.contains('-')));
}
