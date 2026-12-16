use ideapot_adapters::event_wire::recorded_event_to_wire;
use ideapot_application::{
    canonicalize, Actor, ActorKind, CommentAdded, CommentVisibility, DomainEvent, EventHeader,
    RecordedDomainEvent, Uuid,
};
use ideapot_kernel::Decimal;
use ideapot_wire::ActorKindWire;

fn recorded_comment(actor_kind: ActorKind) -> RecordedDomainEvent {
    let event = DomainEvent::CommentAdded(CommentAdded {
        comment_id: 17,
        author_id: "member-17".to_owned(),
        body: "translated".to_owned(),
        reputation_score: Decimal::new(125, 2),
        parent_id: None,
        visibility: CommentVisibility::Public,
    });

    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: Uuid::from_u128(73),
            causation_id: Uuid::from_u128(0xdead),
            correlation_id: Uuid::from_u128(0xdead),
            actor: Actor {
                kind: actor_kind,
                id: "member-17".to_owned(),
            },
            recorded_at: 1_700_000_073,
            stream_id: Uuid::from_u128(73),
            payload: canonicalize(&event),
        },
        event,
    }
}

#[test]
fn recorded_domain_event_translates_without_identity_loss() {
    let recorded = recorded_comment(ActorKind::Human);
    let wire = recorded_event_to_wire(&recorded).expect("recorded event should translate");

    assert_eq!(wire.event_id, Uuid::from_u128(73));
    assert_eq!(wire.stream_id, Uuid::from_u128(73));
    assert_eq!(wire.schema_version, 1);
    assert_eq!(wire.actor.kind, ActorKindWire::Human);
    assert_eq!(wire.actor.id, "member-17");
    assert_eq!(wire.recorded_at, 1_700_000_073);
    assert_eq!(wire.kind, "CommentAdded");
    assert_eq!(wire.payload["comment_id"], 17);
    assert_eq!(wire.payload["body"], "translated");
    assert_eq!(wire.provenance_causation, None);
    assert_eq!(wire.cost, None);
    assert_eq!(wire.source_capability, None);
}

#[test]
fn every_actor_kind_maps_exhaustively() {
    let cases = [
        (ActorKind::Agent, ActorKindWire::Agent),
        (ActorKind::Human, ActorKindWire::Human),
        (ActorKind::System, ActorKindWire::System),
    ];

    for (domain_kind, expected) in cases {
        let wire = recorded_event_to_wire(&recorded_comment(domain_kind))
            .expect("recorded event should translate");
        assert_eq!(wire.actor.kind, expected);
    }
}

#[test]
fn objection_and_correction_codecs_preserve_current_uuid_references() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        AlignmentInvalidated, ChangeCause, ChangeCauseKind, ChangeTarget, ContentRef,
        MaterialCitation, ObjectionPositionMaintained, ObjectionRaised, ObjectionResolved,
        ObjectionStatus, TopicContextAdvanced,
    };
    let id = |n: u128| Uuid::from_u128(0x018f_1cd1_5f65_7000_8000_0000_0000_0000 | n);
    let reference = ContentRef {
        content_id: id(7),
        version: 1,
    };
    let review_event_id = id(9);
    let cause = ChangeCause {
        kind: ChangeCauseKind::ClaimCorrected,
        target: ChangeTarget::Claim { id: id(2) },
        event_id: review_event_id,
    };
    let events = [
        DomainEvent::ObjectionRaised(ObjectionRaised {
            schema_version: 1,
            objection_id: id(6),
            topic_id: id(1),
            claim_id: id(2),
            claim_version: 3,
            cited_evidence: Some(MaterialCitation {
                material_id: id(4),
                version: 2,
            }),
            reason: reference.clone(),
            raised_by: id(5),
        }),
        DomainEvent::ObjectionPositionMaintained(ObjectionPositionMaintained {
            schema_version: 1,
            objection_id: id(6),
            topic_id: id(1),
            claim_id: id(2),
            member: id(8),
            known_reason: Some(reference.clone()),
        }),
        DomainEvent::ObjectionResolved(ObjectionResolved {
            schema_version: 1,
            objection_id: id(6),
            topic_id: id(1),
            claim_id: id(2),
            status: ObjectionStatus::Accepted,
            resolved_by: id(8),
            known_reason: None,
            review_event_id: Some(review_event_id),
        }),
        DomainEvent::ObjectionResolved(ObjectionResolved {
            schema_version: 1,
            objection_id: id(6),
            topic_id: id(1),
            claim_id: id(2),
            status: ObjectionStatus::Unresolved,
            resolved_by: id(8),
            known_reason: Some(reference),
            review_event_id: None,
        }),
        DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
            schema_version: 1,
            topic_id: id(1),
            material_id: None,
            material_version: None,
            cause: Some(cause.clone()),
            advanced_by: id(8),
        }),
        DomainEvent::AlignmentInvalidated(AlignmentInvalidated {
            schema_version: 1,
            alignment_id: id(11),
            topic_id: id(1),
            member: id(8),
            topic_version: 4,
            material_id: None,
            material_version: None,
            cause: Some(cause),
        }),
    ];
    for event in events {
        let mut recorded = recorded_comment(ActorKind::Human);
        recorded.header.event_id = id(20);
        recorded.header.payload = canonicalize(&event);
        recorded.event = event.clone();
        let wire = recorded_event_to_wire(&recorded).expect("objection event wire");
        assert_eq!(wire.event_id, id(20));
        let restored = reconstruct_event(&wire.kind, &serde_json::json!({ "event": wire.payload }))
            .expect("objection event reconstruction");
        assert_eq!(restored, event);
        verify_reconstructed_event_payload(&wire.kind, &restored, &recorded.header.payload)
            .expect("hash-bound objection canonical bytes");
    }
}

#[test]
fn legacy_material_context_bytes_decode_without_a_cause() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_kernel::canonical::CanonicalBytes;
    let event = reconstruct_event(
        "TopicContextAdvanced",
        &serde_json::json!({
            "event": {
                "schema_version": 1,
                "topic_id": Uuid::from_u128(1),
                "material_id": Uuid::from_u128(2),
                "material_version": 4,
                "advanced_by": Uuid::from_u128(5)
            }
        }),
    )
    .expect("old material-only context metadata");
    let hex = include_str!("../../domain/tests/golden/topic_context_advanced.canonical.hex").trim();
    let bytes = (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("golden hex"))
        .collect();
    verify_reconstructed_event_payload(
        "TopicContextAdvanced",
        &event,
        &CanonicalBytes::from_storage(bytes),
    )
    .expect("old canonical bytes remain unchanged");
}

#[test]
fn expert_request_events_roundtrip_the_ledger_codec_and_keep_their_ledger_payload() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{AiSessionEvent, ContentRef, ExpertRequestScope};
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let session = Uuid::from_u128(1);
    let cases = [
        (
            AiSessionEvent::ExpertRequestRecorded {
                session_id: session,
                owner_id: Uuid::from_u128(3),
                request_id: Uuid::from_u128(21),
                topic_id: Uuid::from_u128(2),
                recipient_id: Uuid::from_u128(22),
                question: reference(6),
                reason: reference(7),
                scope: ExpertRequestScope::Recipient,
                context_topic_version: 9,
                source_turn_id: Uuid::from_u128(23),
            },
            "Recipient",
        ),
        (
            AiSessionEvent::ExpertRequestDispatched {
                session_id: session,
                request_id: Uuid::from_u128(21),
            },
            "ExpertRequestDispatched",
        ),
    ];
    for (event, marker) in cases {
        let domain = DomainEvent::AiSession(event);
        let recorded = RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(73),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: Uuid::from_u128(3).to_string(),
                },
                recorded_at: 1,
                stream_id: session,
                payload: canonicalize(&domain),
            },
            event: domain.clone(),
        };
        let wire = recorded_event_to_wire(&recorded).expect("translates");
        assert_eq!(wire.kind, "AiSession");
        assert!(wire.payload.to_string().contains(marker));
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event("AiSession", &metadata).expect("ledger codec decodes");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload("AiSession", &rebuilt, &recorded.header.payload)
            .expect("reconstructed metadata matches the stored canonical payload");
    }
}

#[test]
fn expert_exchange_events_roundtrip_the_ledger_codec_with_exact_payload_keys() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{ContentRef, ExpertExchangeEvent as X};
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let (request, topic, requester, responder) = (
        Uuid::from_u128(21),
        Uuid::from_u128(2),
        Uuid::from_u128(3),
        Uuid::from_u128(22),
    );
    let common = ["request_id", "requester_id", "topic_id"];
    let cases = [
        (
            X::ExpertAnswerRecorded {
                request_id: request,
                topic_id: topic,
                requester_id: requester,
                responder_id: responder,
                answer: reference(6),
                context_topic_version: 9,
            },
            "ExpertAnswerRecorded",
            vec!["answer", "context_topic_version", "responder_id"],
        ),
        (
            X::ExpertRequestDeclined {
                request_id: request,
                topic_id: topic,
                requester_id: requester,
                responder_id: responder,
                note: Some(reference(7)),
                context_topic_version: 9,
            },
            "ExpertRequestDeclined",
            vec!["context_topic_version", "note", "responder_id"],
        ),
        (
            X::ExpertRequestDeclined {
                request_id: request,
                topic_id: topic,
                requester_id: requester,
                responder_id: responder,
                note: None,
                context_topic_version: 9,
            },
            "ExpertRequestDeclined",
            vec!["context_topic_version", "note", "responder_id"],
        ),
        (
            X::ExpertAnswerWithdrawn {
                request_id: request,
                topic_id: topic,
                requester_id: requester,
                responder_id: responder,
            },
            "ExpertAnswerWithdrawn",
            vec!["responder_id"],
        ),
        (
            X::ExpertRequestWithdrawn {
                request_id: request,
                topic_id: topic,
                requester_id: requester,
                recipient_id: responder,
            },
            "ExpertRequestWithdrawn",
            vec!["recipient_id"],
        ),
    ];
    for (event, variant, own) in cases {
        let mut expected: Vec<&str> = common.iter().copied().chain(own).collect();
        expected.sort_unstable();
        let domain = DomainEvent::ExpertExchange(event);
        let recorded = RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(73),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: responder.to_string(),
                },
                recorded_at: 1,
                stream_id: request,
                payload: canonicalize(&domain),
            },
            event: domain.clone(),
        };
        let wire = recorded_event_to_wire(&recorded).expect("translates");
        assert_eq!(wire.kind, "ExpertExchange");
        assert_eq!(wire.stream_id, request);
        let outer = wire.payload.as_object().expect("externally tagged");
        assert_eq!(
            outer.keys().map(String::as_str).collect::<Vec<_>>(),
            vec![variant]
        );
        let fields = outer[variant].as_object().expect("variant fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected, "{variant}");
        let text = wire.payload.to_string();
        for absent in ["session_id", "source_turn_id", "question", "reason"] {
            assert!(!text.contains(absent), "{variant} carries no {absent}");
        }
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event("ExpertExchange", &metadata).expect("ledger codec decodes");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload("ExpertExchange", &rebuilt, &recorded.header.payload)
            .expect("reconstructed metadata matches the stored canonical payload");
    }
}

#[test]
fn notification_events_roundtrip_the_ledger_codec_with_exact_payload_keys() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{AttentionItemKey, NotificationDelivery, NotificationEvent};
    let person = Uuid::from_u128(3);
    let stream = ideapot_application::notification_preferences_stream_id(person);
    let cases = [
        (
            NotificationEvent::NotificationDeliverySet {
                person_id: person,
                expert_requests: NotificationDelivery::DailySummary,
                changes_affecting_me: NotificationDelivery::Immediate,
            },
            "NotificationDeliverySet",
            vec!["changes_affecting_me", "expert_requests", "person_id"],
        ),
        (
            NotificationEvent::AttentionItemsMarkedRead {
                person_id: person,
                item_keys: vec![AttentionItemKey([1; 32]), AttentionItemKey([0xab; 32])],
            },
            "AttentionItemsMarkedRead",
            vec!["item_keys", "person_id"],
        ),
    ];
    for (event, variant, expected) in cases {
        let domain = DomainEvent::Notification(event);
        let recorded = RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: Uuid::from_u128(73),
                causation_id: Uuid::from_u128(0xdead),
                correlation_id: Uuid::from_u128(0xdead),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: person.to_string(),
                },
                recorded_at: 1,
                stream_id: stream,
                payload: canonicalize(&domain),
            },
            event: domain.clone(),
        };
        let wire = recorded_event_to_wire(&recorded).expect("translates");
        assert_eq!(wire.kind, "Notification");
        assert_eq!(wire.stream_id, stream);
        let outer = wire.payload.as_object().expect("externally tagged");
        assert_eq!(
            outer.keys().map(String::as_str).collect::<Vec<_>>(),
            vec![variant]
        );
        let mut keys: Vec<&str> = outer[variant]
            .as_object()
            .expect("variant fields")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, expected, "{variant}");
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event("Notification", &metadata).expect("ledger codec decodes");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload("Notification", &rebuilt, &recorded.header.payload)
            .expect("reconstructed metadata matches the stored canonical payload");
    }
}

fn record_of(domain: &DomainEvent, stream: Uuid) -> RecordedDomainEvent {
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: Uuid::from_u128(73),
            causation_id: Uuid::from_u128(0xdead),
            correlation_id: Uuid::from_u128(0xdead),
            actor: Actor {
                kind: ActorKind::Human,
                id: Uuid::from_u128(3).to_string(),
            },
            recorded_at: 1,
            stream_id: stream,
            payload: canonicalize(domain),
        },
        event: domain.clone(),
    }
}

fn golden_bytes(hex: &str) -> ideapot_kernel::canonical::CanonicalBytes {
    let hex = hex.trim();
    ideapot_kernel::canonical::CanonicalBytes::from_storage(
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("golden hex"))
            .collect(),
    )
}

fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    haystack
        .windows(needle.len())
        .any(|window| window == needle)
}

#[test]
fn key_questions_adopted_roundtrips_the_ledger_codec_as_an_ai_session_event() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{AdoptedKeyQuestion, AiSessionEvent, ContentRef};
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let session = Uuid::from_u128(1);
    let domain = DomainEvent::AiSession(AiSessionEvent::KeyQuestionsAdopted {
        session_id: session,
        owner_id: Uuid::from_u128(3),
        set_id: Uuid::from_u128(40),
        source: reference(41),
        topic_version: 9,
        questions: vec![
            AdoptedKeyQuestion {
                question_id: Uuid::from_u128(42),
                proposal: 1,
                question: reference(43),
                edited: true,
                misunderstandings: vec![reference(44), reference(45)],
            },
            AdoptedKeyQuestion {
                question_id: Uuid::from_u128(46),
                proposal: 2,
                question: reference(47),
                edited: false,
                misunderstandings: vec![],
            },
        ],
    });
    let recorded = record_of(&domain, session);
    // The stored canonical payload names the variant by its `event_type`.
    let stored = recorded.header.payload.as_bytes();
    assert!(contains(stored, b"event_type"));
    assert!(contains(stored, b"KeyQuestionsAdopted"));
    let wire = recorded_event_to_wire(&recorded).expect("translates");
    assert_eq!(wire.kind, "AiSession");
    assert_eq!(wire.stream_id, session);
    let outer = wire.payload.as_object().expect("externally tagged");
    assert_eq!(
        outer.keys().map(String::as_str).collect::<Vec<_>>(),
        vec!["KeyQuestionsAdopted"]
    );
    let fields = outer["KeyQuestionsAdopted"]
        .as_object()
        .expect("variant fields");
    let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "owner_id",
            "questions",
            "session_id",
            "set_id",
            "source",
            "topic_version"
        ]
    );
    let mut question_keys: Vec<&str> = fields["questions"][0]
        .as_object()
        .expect("question fields")
        .keys()
        .map(String::as_str)
        .collect();
    question_keys.sort_unstable();
    assert_eq!(
        question_keys,
        [
            "edited",
            "misunderstandings",
            "proposal",
            "question",
            "question_id"
        ]
    );
    let metadata = serde_json::json!({ "event": wire.payload });
    let rebuilt = reconstruct_event("AiSession", &metadata).expect("ledger codec decodes");
    assert_eq!(rebuilt, domain);
    verify_reconstructed_event_payload("AiSession", &rebuilt, &recorded.header.payload)
        .expect("reconstructed metadata matches the stored canonical payload");
}

#[test]
fn alignment_recorded_roundtrips_with_and_without_private_answers() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        AlignmentOutcome, AlignmentRecorded, ContentRef, KeyQuestionAnswer, MarkedMisunderstanding,
        MisunderstandingMark, PersonalKeyQuestionAnswer, PersonalKeyQuestions,
    };
    let id = Uuid::from_u128;
    let r = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    // The same records the domain goldens pin, so the stored bytes are known.
    let legacy = AlignmentRecorded {
        schema_version: 1,
        alignment_id: id(8),
        topic_id: id(1),
        member: id(2),
        topic_version: 7,
        answers: vec![
            KeyQuestionAnswer {
                question_id: id(5),
                answer: Some(r(9)),
                meaning_unclear: false,
            },
            KeyQuestionAnswer {
                question_id: id(10),
                answer: None,
                meaning_unclear: true,
            },
        ],
        reason: r(11),
        outcome: AlignmentOutcome::Held,
        personal: None,
    };
    let personal = AlignmentRecorded {
        answers: vec![KeyQuestionAnswer {
            question_id: id(5),
            answer: Some(r(9)),
            meaning_unclear: false,
        }],
        outcome: AlignmentOutcome::Aligned,
        personal: Some(PersonalKeyQuestions {
            session_id: id(20),
            set_id: id(21),
            answers: vec![
                PersonalKeyQuestionAnswer {
                    question_id: id(22),
                    question: r(23),
                    answer: Some(r(24)),
                    misunderstandings: vec![
                        MarkedMisunderstanding {
                            misunderstanding: r(25),
                            mark: MisunderstandingMark::Understood,
                        },
                        MarkedMisunderstanding {
                            misunderstanding: r(26),
                            mark: MisunderstandingMark::Disagree,
                        },
                    ],
                },
                PersonalKeyQuestionAnswer {
                    question_id: id(27),
                    question: r(28),
                    answer: None,
                    misunderstandings: vec![MarkedMisunderstanding {
                        misunderstanding: r(29),
                        mark: MisunderstandingMark::Unmarked,
                    }],
                },
            ],
        }),
        ..legacy.clone()
    };
    let base_keys = [
        "alignment_id",
        "answers",
        "member",
        "outcome",
        "reason",
        "schema_version",
        "topic_id",
        "topic_version",
    ];
    for (event, golden, has_personal) in [
        (
            legacy,
            include_str!(
                "../../domain/tests/golden/understanding_alignment_recorded.canonical.hex"
            ),
            false,
        ),
        (
            personal,
            include_str!(
                "../../domain/tests/golden/understanding_alignment_recorded_personal.canonical.hex"
            ),
            true,
        ),
    ] {
        let domain = DomainEvent::AlignmentRecorded(event);
        let recorded = record_of(&domain, id(1));
        assert_eq!(recorded.header.payload, golden_bytes(golden));
        assert_eq!(
            contains(recorded.header.payload.as_bytes(), b"personal"),
            has_personal
        );
        let wire = recorded_event_to_wire(&recorded).expect("translates");
        assert_eq!(wire.kind, "AlignmentRecorded");
        let mut keys: Vec<&str> = wire
            .payload
            .as_object()
            .expect("record fields")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        let mut expected = base_keys.to_vec();
        if has_personal {
            expected.push("personal");
            expected.sort_unstable();
        }
        assert_eq!(keys, expected);
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt =
            reconstruct_event("AlignmentRecorded", &metadata).expect("ledger codec decodes");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload("AlignmentRecorded", &rebuilt, &recorded.header.payload)
            .expect("reconstructed metadata matches the stored canonical payload");
    }
}

#[test]
fn legacy_alignment_recorded_metadata_decodes_without_private_answers() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    let id = Uuid::from_u128;
    // Metadata stored before private key questions existed has no `personal` key.
    let event = reconstruct_event(
        "AlignmentRecorded",
        &serde_json::json!({
            "event": {
                "schema_version": 1,
                "alignment_id": id(8),
                "topic_id": id(1),
                "member": id(2),
                "topic_version": 7,
                "answers": [
                    {"question_id": id(5), "answer": {"content_id": id(9), "version": 1}, "meaning_unclear": false},
                    {"question_id": id(10), "answer": null, "meaning_unclear": true}
                ],
                "reason": {"content_id": id(11), "version": 1},
                "outcome": "Held"
            }
        }),
    )
    .expect("old alignment metadata");
    let DomainEvent::AlignmentRecorded(record) = &event else {
        panic!("an alignment record: {event:?}");
    };
    assert_eq!(record.personal, None);
    verify_reconstructed_event_payload(
        "AlignmentRecorded",
        &event,
        &golden_bytes(include_str!(
            "../../domain/tests/golden/understanding_alignment_recorded.canonical.hex"
        )),
    )
    .expect("old canonical bytes remain unchanged");
}

#[test]
fn decision_officialized_roundtrips_the_ledger_codec_with_exact_payload_keys() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        official_stream_id, ContentRef, DecisionOfficialized, OfficialAgreement,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128, version: u64| ContentRef {
        content_id: id(n),
        version,
    };
    let domain = DomainEvent::DecisionOfficialized(DecisionOfficialized {
        schema_version: 1,
        official_version: 1,
        decision_id: id(2),
        topic_id: id(1),
        wording_version: 2,
        topic_version: 8,
        wording: reference(6, 1),
        conditions: Some(reference(4, 2)),
        uncertainty: None,
        agreements: vec![
            OfficialAgreement {
                member: id(5),
                statement_id: id(9),
            },
            OfficialAgreement {
                member: id(11),
                statement_id: id(12),
            },
        ],
        officialized_by: id(11),
    });
    let stream = official_stream_id(id(1));
    let recorded = record_of(&domain, stream);
    assert_eq!(
        recorded.header.payload,
        golden_bytes(include_str!(
            "../../domain/tests/golden/agreement_decision_officialized.canonical.hex"
        ))
    );
    let wire = recorded_event_to_wire(&recorded).expect("translates");
    assert_eq!(wire.kind, "DecisionOfficialized");
    assert_eq!(wire.stream_id, stream);
    let fields = wire.payload.as_object().expect("payload fields");
    let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "agreements",
            "conditions",
            "decision_id",
            "official_version",
            "officialized_by",
            "schema_version",
            "topic_id",
            "topic_version",
            "uncertainty",
            "wording",
            "wording_version",
        ]
    );
    for agreement in fields["agreements"].as_array().expect("agreements") {
        let mut keys: Vec<&str> = agreement
            .as_object()
            .expect("agreement fields")
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["member", "statement_id"]);
    }
    let metadata = serde_json::json!({ "event": wire.payload });
    let rebuilt =
        reconstruct_event("DecisionOfficialized", &metadata).expect("ledger codec decodes");
    assert_eq!(rebuilt, domain);
    verify_reconstructed_event_payload("DecisionOfficialized", &rebuilt, &recorded.header.payload)
        .expect("reconstructed metadata matches the stored canonical payload");
}

#[test]
fn execution_variants_roundtrip_with_exact_payload_keys() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        execution_stream_id, ContentRef, ExecutionEvent, ExecutionJudgment, Reversibility,
    };
    use ideapot_application::{
        ExecutionCompleted, ExecutionJudgmentHeld, ExecutionJudgmentRequested,
        ExecutionJudgmentStated, ExecutionProgressRecorded, ExecutionRegistered, HeldStatement,
        JudgmentRequestEffect,
    };
    let id = Uuid::from_u128;
    let reference = ContentRef {
        content_id: id(10),
        version: 1,
    };
    let cases = [
        (
            ExecutionEvent::ExecutionRegistered(ExecutionRegistered {
                execution_id: id(2),
                number: 1,
                topic_id: id(1),
                topic_version: 4,
                registered_by: id(3),
                name: reference.clone(),
                description: reference.clone(),
                assignee: id(4),
                official_version: 1,
                official_event_id: id(5),
                reversibility: Reversibility::Unclassified,
            }),
            vec![
                "assignee",
                "description",
                "execution_id",
                "name",
                "number",
                "official_event_id",
                "official_version",
                "registered_by",
                "reversibility",
                "topic_id",
                "topic_version",
            ],
        ),
        (
            ExecutionEvent::ExecutionProgressRecorded(ExecutionProgressRecorded {
                execution_id: id(2),
                topic_id: id(1),
                recorded_by: id(3),
                note: reference.clone(),
            }),
            vec!["execution_id", "note", "recorded_by", "topic_id"],
        ),
        (
            ExecutionEvent::ExecutionCompleted(ExecutionCompleted {
                execution_id: id(2),
                topic_id: id(1),
                completed_by: id(3),
                note: reference.clone(),
            }),
            vec!["completed_by", "execution_id", "note", "topic_id"],
        ),
        (
            ExecutionEvent::ExecutionJudgmentStated(ExecutionJudgmentStated {
                execution_id: id(2),
                topic_id: id(1),
                topic_version: 4,
                round: 1,
                judge: id(3),
                judgment: ExecutionJudgment::Stop,
                reason: reference.clone(),
                conditions: None,
                review_condition: reference,
            }),
            vec![
                "conditions",
                "execution_id",
                "judge",
                "judgment",
                "reason",
                "review_condition",
                "round",
                "topic_id",
                "topic_version",
            ],
        ),
        (
            ExecutionEvent::ExecutionJudgmentHeld(ExecutionJudgmentHeld {
                execution_id: id(2),
                topic_id: id(1),
                topic_version: 4,
                round: 1,
                judgment: ExecutionJudgment::Stop,
                statements: vec![
                    HeldStatement {
                        judge: id(3),
                        statement_id: id(11),
                    },
                    HeldStatement {
                        judge: id(4),
                        statement_id: id(12),
                    },
                ],
            }),
            vec![
                "execution_id",
                "judgment",
                "round",
                "statements",
                "topic_id",
                "topic_version",
            ],
        ),
        (
            ExecutionEvent::JudgmentRequested(ExecutionJudgmentRequested {
                execution_id: id(2),
                topic_id: id(1),
                topic_version: 6,
                round: 2,
                reconsideration: 1,
                official_version: 1,
                effect: JudgmentRequestEffect::Halted,
            }),
            vec![
                "effect",
                "execution_id",
                "official_version",
                "reconsideration",
                "round",
                "topic_id",
                "topic_version",
            ],
        ),
        (
            ExecutionEvent::JudgmentRequested(ExecutionJudgmentRequested {
                execution_id: id(2),
                topic_id: id(1),
                topic_version: 6,
                round: 3,
                reconsideration: 2,
                official_version: 1,
                effect: JudgmentRequestEffect::JudgmentNeeded,
            }),
            vec![
                "effect",
                "execution_id",
                "official_version",
                "reconsideration",
                "round",
                "topic_id",
                "topic_version",
            ],
        ),
    ];
    for (event, expected_keys) in cases {
        let variant = match &event {
            ExecutionEvent::ExecutionRegistered(_) => "ExecutionRegistered",
            ExecutionEvent::ExecutionProgressRecorded(_) => "ExecutionProgressRecorded",
            ExecutionEvent::ExecutionCompleted(_) => "ExecutionCompleted",
            ExecutionEvent::ExecutionJudgmentStated(_) => "ExecutionJudgmentStated",
            ExecutionEvent::ExecutionJudgmentHeld(_) => "ExecutionJudgmentHeld",
            ExecutionEvent::JudgmentRequested(_) => "JudgmentRequested",
        };
        let effect_tag = match &event {
            ExecutionEvent::JudgmentRequested(request) => Some(match request.effect {
                JudgmentRequestEffect::Halted => "Halted",
                JudgmentRequestEffect::JudgmentNeeded => "JudgmentNeeded",
            }),
            _ => None,
        };
        let domain = DomainEvent::Execution(event);
        let recorded = record_of(&domain, execution_stream_id(id(1)));
        let wire = recorded_event_to_wire(&recorded).expect("execution wire");
        assert_eq!(wire.kind, "Execution");
        let outer = wire.payload.as_object().expect("externally tagged event");
        assert_eq!(outer.len(), 1);
        let fields = outer[variant].as_object().expect("execution fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys);
        if let Some(tag) = effect_tag {
            assert_eq!(fields["effect"], serde_json::json!(tag));
        }
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event("Execution", &metadata).expect("execution codec");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload("Execution", &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }
}

#[test]
fn reconsideration_variants_roundtrip_with_exact_payload_keys() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        agreement::decision_stream_id, official_stream_id, ChangeCause, ChangeCauseKind,
        ChangeTarget, ContentRef, NoChangeConfirmation, NoChangeConfirmed, ReconsiderationClosed,
        ReconsiderationEvent, ReconsiderationOpened,
    };
    let id = Uuid::from_u128;
    let cases = [
        (
            ReconsiderationEvent::ReconsiderationOpened(ReconsiderationOpened {
                reconsideration: 1,
                topic_id: id(1),
                decision_id: decision_stream_id(id(1)),
                official_version: 1,
                official_event_id: id(2),
                agreed_topic_version: 5,
                topic_version: 7,
                causes: vec![
                    ChangeCause {
                        kind: ChangeCauseKind::MaterialRevised,
                        target: ChangeTarget::Material { id: id(3) },
                        event_id: id(4),
                    },
                    ChangeCause {
                        kind: ChangeCauseKind::PremiseChanged,
                        target: ChangeTarget::Decision {
                            id: decision_stream_id(id(1)),
                        },
                        event_id: id(4),
                    },
                ],
            }),
            vec![
                "agreed_topic_version",
                "causes",
                "decision_id",
                "official_event_id",
                "official_version",
                "reconsideration",
                "topic_id",
                "topic_version",
            ],
        ),
        (
            ReconsiderationEvent::NoChangeConfirmed(NoChangeConfirmed {
                reconsideration: 1,
                topic_id: id(1),
                topic_version: 7,
                member: id(5),
                reason: ContentRef {
                    content_id: id(6),
                    version: 1,
                },
            }),
            vec![
                "member",
                "reason",
                "reconsideration",
                "topic_id",
                "topic_version",
            ],
        ),
        (
            ReconsiderationEvent::ReconsiderationClosed(ReconsiderationClosed {
                reconsideration: 1,
                topic_id: id(1),
                topic_version: 7,
                confirmations: vec![
                    NoChangeConfirmation {
                        member: id(5),
                        confirmation_id: id(8),
                    },
                    NoChangeConfirmation {
                        member: id(9),
                        confirmation_id: id(10),
                    },
                ],
            }),
            vec![
                "confirmations",
                "reconsideration",
                "topic_id",
                "topic_version",
            ],
        ),
    ];
    for (event, expected_keys) in cases {
        let variant = match &event {
            ReconsiderationEvent::ReconsiderationOpened(_) => "ReconsiderationOpened",
            ReconsiderationEvent::NoChangeConfirmed(_) => "NoChangeConfirmed",
            ReconsiderationEvent::ReconsiderationClosed(_) => "ReconsiderationClosed",
        };
        let domain = DomainEvent::Reconsideration(event);
        let recorded = record_of(&domain, official_stream_id(id(1)));
        let wire = recorded_event_to_wire(&recorded).expect("reconsideration wire");
        assert_eq!(wire.kind, "Reconsideration");
        let outer = wire.payload.as_object().expect("externally tagged event");
        assert_eq!(outer.len(), 1);
        let fields = outer[variant].as_object().expect("reconsideration fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys);
        if let Some(confirmations) = fields.get("confirmations") {
            for confirmation in confirmations.as_array().expect("confirmations") {
                let mut keys: Vec<&str> = confirmation
                    .as_object()
                    .expect("confirmation fields")
                    .keys()
                    .map(String::as_str)
                    .collect();
                keys.sort_unstable();
                assert_eq!(keys, ["confirmation_id", "member"]);
            }
        }
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt =
            reconstruct_event("Reconsideration", &metadata).expect("reconsideration codec");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload("Reconsideration", &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }
}

fn premise_decision_proposed(premises: Option<Vec<Uuid>>) -> ideapot_application::DecisionProposed {
    let id = Uuid::from_u128;
    ideapot_application::DecisionProposed {
        schema_version: 1,
        decision_id: id(2),
        topic_id: id(1),
        topic_version: 7,
        wording: ideapot_application::ContentRef {
            content_id: id(3),
            version: 1,
        },
        conditions: Some(ideapot_application::ContentRef {
            content_id: id(4),
            version: 2,
        }),
        uncertainty: None,
        proposed_by: id(5),
        premises,
    }
}

fn premise_decision_revised(premises: Option<Vec<Uuid>>) -> ideapot_application::DecisionRevised {
    let id = Uuid::from_u128;
    let reference = |n: u128| ideapot_application::ContentRef {
        content_id: id(n),
        version: 1,
    };
    ideapot_application::DecisionRevised {
        schema_version: 1,
        decision_id: id(2),
        topic_id: id(1),
        topic_version: 8,
        wording_version: 2,
        wording: reference(6),
        conditions: None,
        uncertainty: Some(reference(7)),
        reason: reference(8),
        revised_by: id(5),
        premises,
    }
}

#[test]
fn premise_links_and_premise_carriers_roundtrip_the_ledger_codec() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        agreement::decision_stream_id, AlignmentInvalidated, ChangeCause, ChangeCauseKind,
        ChangeTarget, TopicContextAdvanced,
    };
    let id = Uuid::from_u128;
    let cause = ChangeCause {
        kind: ChangeCauseKind::PremiseChanged,
        target: ChangeTarget::Decision {
            id: decision_stream_id(id(1)),
        },
        event_id: id(9),
    };
    let cases = [
        (
            DomainEvent::DecisionProposed(premise_decision_proposed(Some(vec![id(13), id(14)]))),
            decision_stream_id(id(1)),
            include_str!(
                "../../domain/tests/golden/agreement_decision_proposed_premises.canonical.hex"
            ),
        ),
        (
            DomainEvent::DecisionRevised(premise_decision_revised(Some(vec![id(14), id(15)]))),
            decision_stream_id(id(1)),
            include_str!(
                "../../domain/tests/golden/agreement_decision_revised_premises.canonical.hex"
            ),
        ),
        (
            DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                schema_version: 1,
                topic_id: id(1),
                material_id: None,
                material_version: None,
                cause: Some(cause.clone()),
                advanced_by: id(8),
            }),
            id(1),
            include_str!("../../domain/tests/golden/premise_changed_topic.canonical.hex"),
        ),
        (
            DomainEvent::AlignmentInvalidated(AlignmentInvalidated {
                schema_version: 1,
                alignment_id: id(11),
                topic_id: id(1),
                member: id(8),
                topic_version: 4,
                material_id: None,
                material_version: None,
                cause: Some(cause),
            }),
            id(11),
            include_str!("../../domain/tests/golden/premise_changed_alignment.canonical.hex"),
        ),
    ];
    for (domain, stream, golden) in cases {
        let recorded = record_of(&domain, stream);
        assert_eq!(recorded.header.payload, golden_bytes(golden));
        let wire = recorded_event_to_wire(&recorded).expect("premise event wire");
        let fields = wire.payload.as_object().expect("payload fields");
        match &domain {
            DomainEvent::DecisionProposed(_) | DomainEvent::DecisionRevised(_) => {
                assert_eq!(fields["premises"].as_array().expect("premise ids").len(), 2);
            }
            _ => {
                assert!(!fields.contains_key("material_id"));
                assert!(!fields.contains_key("material_version"));
                let target = fields["cause"]["target"]
                    .as_object()
                    .expect("externally tagged target");
                assert!(target.contains_key("Decision"));
                assert_eq!(fields["cause"]["kind"].as_str(), Some("PremiseChanged"));
            }
        }
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("premise codec decodes");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }
}

#[test]
fn decision_json_without_premises_decodes_and_keeps_its_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    let proposed = r#"{"schema_version":1,"decision_id":"00000000-0000-0000-0000-000000000002","topic_id":"00000000-0000-0000-0000-000000000001","topic_version":7,"wording":{"content_id":"00000000-0000-0000-0000-000000000003","version":1},"conditions":{"content_id":"00000000-0000-0000-0000-000000000004","version":2},"uncertainty":null,"proposed_by":"00000000-0000-0000-0000-000000000005"}"#;
    let revised = r#"{"schema_version":1,"decision_id":"00000000-0000-0000-0000-000000000002","topic_id":"00000000-0000-0000-0000-000000000001","topic_version":8,"wording_version":2,"wording":{"content_id":"00000000-0000-0000-0000-000000000006","version":1},"conditions":null,"uncertainty":{"content_id":"00000000-0000-0000-0000-000000000007","version":1},"reason":{"content_id":"00000000-0000-0000-0000-000000000008","version":1},"revised_by":"00000000-0000-0000-0000-000000000005"}"#;
    for (kind, legacy, golden) in [
        (
            "DecisionProposed",
            proposed,
            include_str!("../../domain/tests/golden/agreement_decision_proposed.canonical.hex"),
        ),
        (
            "DecisionRevised",
            revised,
            include_str!("../../domain/tests/golden/agreement_decision_revised.canonical.hex"),
        ),
    ] {
        let metadata = serde_json::from_str(&format!(r#"{{"event":{legacy}}}"#)).expect("JSON");
        let event = reconstruct_event(kind, &metadata).expect("old decision metadata decodes");
        let reencoded = match &event {
            DomainEvent::DecisionProposed(event) => {
                assert_eq!(event, &premise_decision_proposed(None));
                serde_json::to_string(event)
            }
            DomainEvent::DecisionRevised(event) => {
                assert_eq!(event, &premise_decision_revised(None));
                serde_json::to_string(event)
            }
            other => panic!("unexpected event {other:?}"),
        }
        .expect("serialize");
        assert_eq!(reencoded, legacy);
        verify_reconstructed_event_payload(kind, &event, &golden_bytes(golden))
            .expect("old canonical bytes remain unchanged");
        let wire = recorded_event_to_wire(&record_of(&event, Uuid::from_u128(2)))
            .expect("old decision wire");
        assert!(!wire
            .payload
            .as_object()
            .expect("payload fields")
            .contains_key("premises"));
    }
}

#[test]
fn scope_objection_variants_roundtrip_with_exact_payload_keys_and_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        scope_objection_stream_id, ContentRef, ScopeJudgment, ScopeJudgmentRef,
        ScopeObjectionEvent, ScopeObjectionJudged, ScopeObjectionRaised, ScopeObjectionResolved,
        ScopeOutcome,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    // The same values as the domain goldens.
    let cases = [
        (
            ScopeObjectionEvent::ScopeObjectionRaised(ScopeObjectionRaised {
                objection: 1,
                objection_id: id(2),
                topic_id: id(1),
                topic_version: 7,
                objector: id(4),
                impact: reference(5),
                reason: reference(6),
            }),
            vec![
                "impact",
                "objection",
                "objection_id",
                "objector",
                "reason",
                "topic_id",
                "topic_version",
            ],
            include_str!("../../domain/tests/golden/topic_scope_objection_raised.canonical.hex"),
        ),
        (
            ScopeObjectionEvent::ScopeObjectionJudged(ScopeObjectionJudged {
                objection: 1,
                topic_id: id(1),
                topic_version: 7,
                party: id(3),
                judgment: ScopeJudgment::Accept,
                reason: reference(8),
            }),
            vec![
                "judgment",
                "objection",
                "party",
                "reason",
                "topic_id",
                "topic_version",
            ],
            include_str!("../../domain/tests/golden/topic_scope_objection_judged.canonical.hex"),
        ),
        (
            ScopeObjectionEvent::ScopeObjectionResolved(ScopeObjectionResolved {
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
            }),
            vec![
                "judgments",
                "objection",
                "outcome",
                "topic_id",
                "topic_version",
            ],
            include_str!("../../domain/tests/golden/topic_scope_objection_resolved.canonical.hex"),
        ),
    ];
    for (event, expected_keys, golden) in cases {
        let variant = match &event {
            ScopeObjectionEvent::ScopeObjectionRaised(_) => "ScopeObjectionRaised",
            ScopeObjectionEvent::ScopeObjectionJudged(_) => "ScopeObjectionJudged",
            ScopeObjectionEvent::ScopeObjectionResolved(_) => "ScopeObjectionResolved",
        };
        let domain = DomainEvent::ScopeObjection(event);
        let recorded = record_of(&domain, scope_objection_stream_id(id(1)));
        assert_eq!(recorded.header.payload, golden_bytes(golden));
        let wire = recorded_event_to_wire(&recorded).expect("scope objection wire");
        assert_eq!(wire.kind, "ScopeObjection");
        let outer = wire.payload.as_object().expect("externally tagged event");
        assert_eq!(outer.len(), 1);
        let fields = outer[variant].as_object().expect("scope objection fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys);
        if let Some(judgments) = fields.get("judgments") {
            for judgment in judgments.as_array().expect("judgments") {
                let mut keys: Vec<&str> = judgment
                    .as_object()
                    .expect("judgment fields")
                    .keys()
                    .map(String::as_str)
                    .collect();
                keys.sort_unstable();
                assert_eq!(keys, ["judgment_id", "party"]);
            }
            assert_eq!(fields["outcome"].as_str(), Some("Accepted"));
        }
        if let Some(judgment) = fields.get("judgment") {
            assert_eq!(judgment.as_str(), Some("Accept"));
        }
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt =
            reconstruct_event("ScopeObjection", &metadata).expect("scope objection codec");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload("ScopeObjection", &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }
}

#[test]
fn participation_scope_carrier_roundtrips_the_ledger_codec() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{ChangeCause, ChangeCauseKind, ChangeTarget, TopicContextAdvanced};
    let id = Uuid::from_u128;
    let domain = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: id(1),
        material_id: None,
        material_version: None,
        cause: Some(ChangeCause {
            kind: ChangeCauseKind::ParticipationScopeAccepted,
            target: ChangeTarget::ScopeObjection { id: id(2) },
            event_id: id(11),
        }),
        advanced_by: id(3),
    });
    let recorded = record_of(&domain, id(1));
    assert_eq!(
        recorded.header.payload,
        golden_bytes(include_str!(
            "../../domain/tests/golden/topic_context_advanced_participation_scope.canonical.hex"
        ))
    );
    let wire = recorded_event_to_wire(&recorded).expect("participation carrier wire");
    assert_eq!(wire.kind, "TopicContextAdvanced");
    let fields = wire.payload.as_object().expect("payload fields");
    assert!(!fields.contains_key("material_id"));
    assert!(!fields.contains_key("material_version"));
    assert_eq!(
        fields["cause"]["kind"].as_str(),
        Some("ParticipationScopeAccepted")
    );
    assert_eq!(
        fields["cause"]["target"]["ScopeObjection"]["id"].as_str(),
        Some(id(2).to_string().as_str())
    );
    let metadata = serde_json::json!({ "event": wire.payload });
    let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("carrier codec decodes");
    assert_eq!(rebuilt, domain);
    verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
        .expect("canonical payload preserved");
}

#[test]
fn client_relay_variants_roundtrip_with_exact_payload_keys_and_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        agreement::decision_stream_id, client_relay_stream_id, ClientChannel, ClientContextTarget,
        ClientNoResponseRecorded, ClientQuestionPosed, ClientQuestionRelayed, ClientRelayEvent,
        ClientReviewOutcome, ClientReviewRecorded, ClientReviewReplaces, ClientStatementCorrected,
        ClientStatementKind, ClientStatementRecorded, ContentRef, MaterialCitation,
        RelayedOfficialStanding, ResultReviewRelayed,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    // The same values as the domain goldens.
    let answer = ClientStatementRecorded {
        statement: 1,
        statement_id: id(2),
        topic_id: id(1),
        topic_version: 7,
        kind: ClientStatementKind::Answer { question: 1 },
        quote: reference(6),
        speaker: reference(7),
        channel: ClientChannel::Email,
        source_time_micros: 1_762_128_000_000_000,
        recorder: id(4),
        changes: None,
        supersedes: None,
    };
    let statement_keys = vec![
        "channel",
        "kind",
        "quote",
        "recorder",
        "source_time_micros",
        "speaker",
        "statement",
        "statement_id",
        "topic_id",
        "topic_version",
    ];
    let mut superseding_keys = statement_keys.clone();
    superseding_keys.push("supersedes");
    superseding_keys.sort_unstable();
    let result_relay_keys = vec![
        "channel",
        "official_event_id",
        "official_topic_version",
        "official_version",
        "relayed_on_micros",
        "relayer",
        "result_relay",
        "standing",
        "topic_id",
        "topic_version",
        "wording_version",
    ];
    let result_relayed = ResultReviewRelayed {
        result_relay: 1,
        topic_id: id(1),
        topic_version: 9,
        official_event_id: id(5),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
        standing: RelayedOfficialStanding::Current,
        channel: ClientChannel::Email,
        relayed_on_micros: 1_762_128_000_000_000,
        relayer: id(4),
    };
    // Every key always, `null` for an absent option; the canonical map omits
    // the absent ones.
    let review_keys = vec![
        "changes",
        "channel",
        "evidence",
        "official_version",
        "outcome",
        "quote",
        "recorder",
        "replaces",
        "result_relay",
        "review",
        "review_id",
        "source_time_micros",
        "speaker",
        "topic_id",
        "topic_version",
    ];
    let accepted = ClientReviewRecorded {
        review: 1,
        review_id: id(20),
        topic_id: id(1),
        topic_version: 9,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcome::Accepted,
        quote: reference(6),
        speaker: reference(7),
        channel: ClientChannel::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        evidence: None,
        replaces: None,
        changes: None,
        recorder: id(4),
    };
    let cases = [
        (
            ClientRelayEvent::ClientQuestionPosed(ClientQuestionPosed {
                question: 1,
                topic_id: id(1),
                topic_version: 7,
                author: id(3),
                body: reference(5),
            }),
            vec!["author", "body", "question", "topic_id", "topic_version"],
            include_str!("../../domain/tests/golden/client_relay_question_posed.canonical.hex"),
        ),
        (
            ClientRelayEvent::ClientStatementRecorded(answer.clone()),
            statement_keys,
            include_str!("../../domain/tests/golden/client_relay_statement_recorded.canonical.hex"),
        ),
        (
            ClientRelayEvent::ClientStatementCorrected(ClientStatementCorrected {
                statement: 1,
                statement_id: id(2),
                topic_id: id(1),
                topic_version: 7,
                version: 2,
                quote: reference(8),
                speaker: reference(9),
                channel: ClientChannel::Email,
                source_time_micros: 1_762_128_000_000_000,
                reason: reference(10),
                corrected_by: id(4),
            }),
            vec![
                "channel",
                "corrected_by",
                "quote",
                "reason",
                "source_time_micros",
                "speaker",
                "statement",
                "statement_id",
                "topic_id",
                "topic_version",
                "version",
            ],
            include_str!(
                "../../domain/tests/golden/client_relay_statement_corrected.canonical.hex"
            ),
        ),
        (
            ClientRelayEvent::ClientStatementRecorded(ClientStatementRecorded {
                statement: 2,
                supersedes: Some(1),
                ..answer
            }),
            superseding_keys,
            include_str!(
                "../../domain/tests/golden/client_relay_statement_recorded_supersedes.canonical.hex"
            ),
        ),
        (
            ClientRelayEvent::ClientQuestionRelayed(ClientQuestionRelayed {
                relay: 1,
                question: 1,
                topic_id: id(1),
                topic_version: 7,
                channel: ClientChannel::Email,
                relayed_on_micros: 1_762_128_000_000_000,
                relayer: id(4),
            }),
            vec![
                "channel",
                "question",
                "relay",
                "relayed_on_micros",
                "relayer",
                "topic_id",
                "topic_version",
            ],
            include_str!("../../domain/tests/golden/client_relay_question_relayed.canonical.hex"),
        ),
        (
            ClientRelayEvent::ClientNoResponseRecorded(ClientNoResponseRecorded {
                no_response: 1,
                question: 1,
                relay: 1,
                topic_id: id(1),
                topic_version: 7,
                checked_on_micros: 1_762_732_800_000_000,
                reason: reference(8),
                recorder: id(3),
            }),
            vec![
                "checked_on_micros",
                "no_response",
                "question",
                "reason",
                "recorder",
                "relay",
                "topic_id",
                "topic_version",
            ],
            include_str!(
                "../../domain/tests/golden/client_relay_no_response_recorded.canonical.hex"
            ),
        ),
        (
            ClientRelayEvent::ResultReviewRelayed(result_relayed.clone()),
            result_relay_keys.clone(),
            include_str!(
                "../../domain/tests/golden/client_relay_result_review_relayed.canonical.hex"
            ),
        ),
        (
            ClientRelayEvent::ResultReviewRelayed(ResultReviewRelayed {
                result_relay: 2,
                topic_version: 10,
                standing: RelayedOfficialStanding::UnderReconsideration {
                    reconsideration: 1,
                    since_topic_version: 8,
                },
                channel: ClientChannel::Call,
                relayed_on_micros: 1_762_214_400_000_000,
                relayer: id(3),
                ..result_relayed
            }),
            result_relay_keys,
            include_str!(
                "../../domain/tests/golden/client_relay_result_review_relayed_under_reconsideration.canonical.hex"
            ),
        ),
        (
            ClientRelayEvent::ClientReviewRecorded(accepted.clone()),
            review_keys.clone(),
            include_str!(
                "../../domain/tests/golden/client_relay_review_recorded_accepted.canonical.hex"
            ),
        ),
        (
            ClientRelayEvent::ClientReviewRecorded(ClientReviewRecorded {
                review: 2,
                review_id: id(21),
                outcome: ClientReviewOutcome::ConditionallyAccepted {
                    conditions: reference(8),
                },
                evidence: Some(MaterialCitation {
                    material_id: id(30),
                    version: 2,
                }),
                replaces: Some(ClientReviewReplaces::Correction {
                    review: 1,
                    reason: reference(9),
                }),
                ..accepted.clone()
            }),
            review_keys.clone(),
            include_str!(
                "../../domain/tests/golden/client_relay_review_recorded_conditional_correction.canonical.hex"
            ),
        ),
        (
            ClientRelayEvent::ClientReviewRecorded(ClientReviewRecorded {
                review: 3,
                review_id: id(22),
                outcome: ClientReviewOutcome::ChangeRequested,
                replaces: Some(ClientReviewReplaces::LaterResponse { review: 2 }),
                changes: Some(vec![ClientContextTarget::Decision {
                    id: decision_stream_id(id(1)),
                    version: 1,
                }]),
                recorder: id(3),
                ..accepted
            }),
            review_keys,
            include_str!(
                "../../domain/tests/golden/client_relay_review_recorded_change_request.canonical.hex"
            ),
        ),
    ];
    for (event, expected_keys, golden) in cases {
        let variant = match &event {
            ClientRelayEvent::ClientQuestionPosed(_) => "ClientQuestionPosed",
            ClientRelayEvent::ClientStatementRecorded(_) => "ClientStatementRecorded",
            ClientRelayEvent::ClientStatementCorrected(_) => "ClientStatementCorrected",
            ClientRelayEvent::ClientQuestionRelayed(_) => "ClientQuestionRelayed",
            ClientRelayEvent::ClientNoResponseRecorded(_) => "ClientNoResponseRecorded",
            ClientRelayEvent::ResultReviewRelayed(_) => "ResultReviewRelayed",
            ClientRelayEvent::ClientReviewRecorded(_) => "ClientReviewRecorded",
        };
        let domain = DomainEvent::ClientRelay(event);
        let recorded = record_of(&domain, client_relay_stream_id(id(1)));
        assert_eq!(recorded.header.payload, golden_bytes(golden));
        let wire = recorded_event_to_wire(&recorded).expect("client relay wire");
        assert_eq!(wire.kind, "ClientRelay");
        let outer = wire.payload.as_object().expect("externally tagged event");
        assert_eq!(outer.len(), 1);
        let fields = outer[variant].as_object().expect("client relay fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys);
        // Every payload key with a value is a canonical key; the canonical
        // map adds only `event_type` and omits an absent option, which the
        // payload of a client review response writes as `null`.
        let stored = recorded.header.payload.as_bytes();
        for key in &keys {
            if fields[*key].is_null() {
                assert_eq!(variant, "ClientReviewRecorded", "null payload key {key}");
                assert!(
                    !contains(stored, key.as_bytes()),
                    "absent canonical key {key}"
                );
                continue;
            }
            assert!(contains(stored, key.as_bytes()), "canonical key {key}");
        }
        assert!(contains(stored, variant.as_bytes()), "canonical event type");
        if let Some(supersedes) = fields.get("supersedes") {
            assert_eq!(supersedes, &serde_json::json!(1));
        }
        match variant {
            "ClientStatementCorrected" => {
                assert_eq!(
                    fields["reason"],
                    serde_json::json!({ "content_id": id(10), "version": 1 })
                );
                assert_eq!(fields["version"], serde_json::json!(2));
            }
            // A relay and a no response carry numbers and dates only, never
            // a statement number or entity id.
            "ClientQuestionRelayed" => {
                assert_eq!(fields["relay"], serde_json::json!(1));
                assert_eq!(fields["channel"].as_str(), Some("Email"));
                assert_eq!(
                    fields["relayed_on_micros"],
                    serde_json::json!(1_762_128_000_000_000_i64)
                );
            }
            "ClientNoResponseRecorded" => {
                assert_eq!(
                    fields["reason"],
                    serde_json::json!({ "content_id": id(8), "version": 1 })
                );
                assert_eq!(
                    (&fields["no_response"], &fields["relay"]),
                    (&serde_json::json!(1), &serde_json::json!(1))
                );
                assert_eq!(
                    fields["checked_on_micros"],
                    serde_json::json!(1_762_732_800_000_000_i64)
                );
            }
            // A result relay carries the official record's id and versions,
            // its standing as a map or tag, and no content reference.
            "ResultReviewRelayed" => {
                assert!(!fields.contains_key("reason"));
                assert_eq!(fields["official_event_id"], serde_json::json!(id(5)));
                assert_eq!(
                    (
                        &fields["official_version"],
                        &fields["wording_version"],
                        &fields["official_topic_version"]
                    ),
                    (
                        &serde_json::json!(1),
                        &serde_json::json!(1),
                        &serde_json::json!(7)
                    )
                );
                if fields["result_relay"] == serde_json::json!(1) {
                    assert_eq!(fields["standing"], serde_json::json!("Current"));
                    assert_eq!(fields["channel"].as_str(), Some("Email"));
                } else {
                    assert_eq!(
                        fields["standing"],
                        serde_json::json!({ "UnderReconsideration": {
                            "reconsideration": 1,
                            "since_topic_version": 8
                        } })
                    );
                    assert_eq!(fields["channel"].as_str(), Some("Call"));
                }
            }
            // A client review response carries numbers, its outcome, the
            // client's words by reference and, only when present, its
            // evidence, replacement and marks.
            "ClientReviewRecorded" => {
                assert_eq!(
                    (&fields["result_relay"], &fields["official_version"]),
                    (&serde_json::json!(1), &serde_json::json!(1))
                );
                match fields["review"].as_u64() {
                    Some(1) => {
                        assert_eq!(fields["outcome"], serde_json::json!("Accepted"));
                        for absent in ["evidence", "replaces", "changes"] {
                            assert!(fields[absent].is_null(), "{absent}");
                        }
                    }
                    Some(2) => {
                        assert_eq!(
                            fields["outcome"],
                            serde_json::json!({ "ConditionallyAccepted": {
                                "conditions": { "content_id": id(8), "version": 1 }
                            } })
                        );
                        assert_eq!(
                            fields["evidence"],
                            serde_json::json!({ "material_id": id(30), "version": 2 })
                        );
                        assert_eq!(
                            fields["replaces"],
                            serde_json::json!({ "Correction": {
                                "review": 1,
                                "reason": { "content_id": id(9), "version": 1 }
                            } })
                        );
                        assert!(contains(stored, b"ConditionallyAccepted"));
                        assert!(contains(stored, b"Correction"));
                    }
                    _ => {
                        assert_eq!(fields["outcome"], serde_json::json!("ChangeRequested"));
                        assert_eq!(
                            fields["replaces"],
                            serde_json::json!({ "LaterResponse": { "review": 2 } })
                        );
                        assert_eq!(
                            fields["changes"],
                            serde_json::json!([
                                { "Decision": { "id": decision_stream_id(id(1)), "version": 1 } },
                            ])
                        );
                        assert!(contains(stored, b"LaterResponse"));
                    }
                }
            }
            _ => assert!(!fields.contains_key("reason")),
        }
        if let Some(kind) = fields.get("kind") {
            assert_eq!(kind, &serde_json::json!({ "Answer": { "question": 1 } }));
            assert_eq!(fields["channel"].as_str(), Some("Email"));
            for content in ["quote", "speaker"] {
                let mut keys: Vec<&str> = fields[content]
                    .as_object()
                    .expect("content reference fields")
                    .keys()
                    .map(String::as_str)
                    .collect();
                keys.sort_unstable();
                assert_eq!(keys, ["content_id", "version"]);
            }
        }
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event("ClientRelay", &metadata).expect("client relay codec");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload("ClientRelay", &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }
}

#[test]
fn client_statement_context_change_roundtrips_with_canonical_payload_keys() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        agreement::decision_stream_id, client_relay_stream_id, context_cause, revision_cause,
        ChangeCause, ChangeCauseKind, ChangeTarget, ClientChannel, ClientContextTarget,
        ClientRelayEvent, ClientStatementKind, ClientStatementRecorded, ContentRef,
        TopicContextAdvanced,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    // The same values as the domain goldens: the entry 1 statement, then the
    // same statement marking a claim, an invariant and the decision.
    let unmarked = ClientStatementRecorded {
        statement: 1,
        statement_id: id(2),
        topic_id: id(1),
        topic_version: 7,
        kind: ClientStatementKind::Answer { question: 1 },
        quote: reference(6),
        speaker: reference(7),
        channel: ClientChannel::Email,
        source_time_micros: 1_762_128_000_000_000,
        recorder: id(4),
        changes: None,
        supersedes: None,
    };
    let marked = ClientStatementRecorded {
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
        ..unmarked.clone()
    };
    let statement_keys = [
        "channel",
        "kind",
        "quote",
        "recorder",
        "source_time_micros",
        "speaker",
        "statement",
        "statement_id",
        "topic_id",
        "topic_version",
    ];
    let mut marked_keys = statement_keys.to_vec();
    marked_keys.push("changes");
    marked_keys.sort_unstable();
    let cases = [
        (
            unmarked.clone(),
            statement_keys.to_vec(),
            include_str!("../../domain/tests/golden/client_relay_statement_recorded.canonical.hex"),
        ),
        (
            marked.clone(),
            marked_keys,
            include_str!(
                "../../domain/tests/golden/client_relay_statement_recorded_context.canonical.hex"
            ),
        ),
    ];
    for (statement, expected_keys, golden) in cases {
        let is_marked = statement.changes.is_some();
        let domain = DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(statement));
        let recorded = record_of(&domain, client_relay_stream_id(id(1)));
        // An unmarked statement keeps the entry 1 bytes; a marked one adds
        // only the `changes` key to the canonical map.
        assert_eq!(recorded.header.payload, golden_bytes(golden));
        let stored = recorded.header.payload.as_bytes();
        assert_eq!(contains(stored, b"changes"), is_marked);
        let wire = recorded_event_to_wire(&recorded).expect("client statement wire");
        assert_eq!(wire.kind, "ClientRelay");
        let outer = wire.payload.as_object().expect("externally tagged event");
        assert_eq!(outer.len(), 1);
        let fields = outer["ClientStatementRecorded"]
            .as_object()
            .expect("client statement fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys);
        // Every payload key is a canonical key; the canonical map adds only
        // `event_type`.
        for key in &keys {
            assert!(contains(stored, key.as_bytes()), "canonical key {key}");
        }
        if is_marked {
            // The serde shape is externally tagged; the canonical shape is
            // the `ChangeTarget` map (`id`, `kind`) plus `version`.
            assert_eq!(
                fields["changes"],
                serde_json::json!([
                    { "Claim": { "id": id(8), "version": 1 } },
                    { "Invariant": { "id": id(9), "version": 2 } },
                    { "Decision": { "id": decision_stream_id(id(1)), "version": 1 } },
                ])
            );
            for tag in ["Claim", "Invariant", "Decision"] {
                assert!(contains(stored, tag.as_bytes()), "canonical target {tag}");
            }
        }
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event("ClientRelay", &metadata).expect("client relay codec");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload("ClientRelay", &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }

    // The carrier the marked statement writes on the topic stream.
    let cause = ChangeCause {
        kind: ChangeCauseKind::ClientStatementRecorded,
        target: ChangeTarget::ClientStatement { id: id(2) },
        event_id: id(10),
    };
    assert_eq!(context_cause(id(10), &marked), Some(cause.clone()));
    assert_eq!(context_cause(id(10), &unmarked), None);
    // A correction or supersession writes the same carrier shape: the same
    // golden bytes for the same target and source event.
    assert_eq!(revision_cause(id(10), id(2)), cause);
    let domain = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: id(1),
        material_id: None,
        material_version: None,
        cause: Some(cause),
        advanced_by: id(4),
    });
    let recorded = record_of(&domain, id(1));
    assert_eq!(
        recorded.header.payload,
        golden_bytes(include_str!(
            "../../domain/tests/golden/topic_context_advanced_client_statement.canonical.hex"
        ))
    );
    let wire = recorded_event_to_wire(&recorded).expect("client statement carrier wire");
    assert_eq!(wire.kind, "TopicContextAdvanced");
    let fields = wire.payload.as_object().expect("payload fields");
    let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["advanced_by", "cause", "schema_version", "topic_id"]);
    assert_eq!(
        fields["cause"],
        serde_json::json!({
            "kind": "ClientStatementRecorded",
            "target": { "ClientStatement": { "id": id(2) } },
            "event_id": id(10),
        })
    );
    let stored = recorded.header.payload.as_bytes();
    for key in keys.iter().chain(&["event_id", "kind", "target"]) {
        assert!(contains(stored, key.as_bytes()), "canonical key {key}");
    }
    assert!(contains(stored, b"ClientStatementRecorded"));
    assert!(!contains(stored, b"material_id"));
    assert!(!contains(stored, b"material_version"));
    let metadata = serde_json::json!({ "event": wire.payload });
    let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("carrier codec decodes");
    assert_eq!(rebuilt, domain);
    verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
        .expect("canonical payload preserved");
}

#[test]
fn client_review_context_change_carrier_roundtrips_with_canonical_payload_keys() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        agreement::decision_stream_id, review_context_cause, ChangeCause, ChangeCauseKind,
        ChangeTarget, ClientChannel, ClientContextTarget, ClientReviewOutcome,
        ClientReviewRecorded, ClientReviewReplaces, ContentRef, TopicContextAdvanced,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    // The domain change-request golden: its cause is the carrier's.
    let marked = ClientReviewRecorded {
        review: 3,
        review_id: id(22),
        topic_id: id(1),
        topic_version: 9,
        result_relay: 1,
        official_version: 1,
        outcome: ClientReviewOutcome::ChangeRequested,
        quote: reference(6),
        speaker: reference(7),
        channel: ClientChannel::Meeting,
        source_time_micros: 1_762_128_000_000_000,
        evidence: None,
        replaces: Some(ClientReviewReplaces::LaterResponse { review: 2 }),
        changes: Some(vec![ClientContextTarget::Decision {
            id: decision_stream_id(id(1)),
            version: 1,
        }]),
        recorder: id(3),
    };
    let cause = ChangeCause {
        kind: ChangeCauseKind::ClientReviewRecorded,
        target: ChangeTarget::ClientReview { id: id(22) },
        event_id: id(40),
    };
    assert_eq!(review_context_cause(id(40), &marked), Some(cause.clone()));
    let unmarked = ClientReviewRecorded {
        changes: None,
        ..marked
    };
    assert_eq!(review_context_cause(id(40), &unmarked), None);
    let domain = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: id(1),
        material_id: None,
        material_version: None,
        cause: Some(cause),
        advanced_by: id(3),
    });
    let recorded = record_of(&domain, id(1));
    assert_eq!(
        recorded.header.payload,
        golden_bytes(include_str!(
            "../../domain/tests/golden/topic_context_advanced_client_review.canonical.hex"
        ))
    );
    let wire = recorded_event_to_wire(&recorded).expect("client review carrier wire");
    assert_eq!(wire.kind, "TopicContextAdvanced");
    let fields = wire.payload.as_object().expect("payload fields");
    let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["advanced_by", "cause", "schema_version", "topic_id"]);
    assert_eq!(
        fields["cause"],
        serde_json::json!({
            "kind": "ClientReviewRecorded",
            "target": { "ClientReview": { "id": id(22) } },
            "event_id": id(40),
        })
    );
    let stored = recorded.header.payload.as_bytes();
    for key in keys.iter().chain(&["event_id", "kind", "target"]) {
        assert!(contains(stored, key.as_bytes()), "canonical key {key}");
    }
    assert!(contains(stored, b"ClientReviewRecorded"));
    assert!(contains(stored, b"ClientReview"));
    assert!(!contains(stored, b"material_id"));
    assert!(!contains(stored, b"material_version"));
    let metadata = serde_json::json!({ "event": wire.payload });
    let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("carrier codec decodes");
    assert_eq!(rebuilt, domain);
    verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
        .expect("canonical payload preserved");
}

#[test]
fn concept_correction_carriers_roundtrip_with_canonical_payload_keys() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        official_stream_id, ChangeCause, ChangeCauseKind, ChangeTarget, ReconsiderationEvent,
        ReconsiderationOpened, TopicContextAdvanced,
    };
    let id = Uuid::from_u128;
    let cause = ChangeCause {
        kind: ChangeCauseKind::ConceptCorrected,
        target: ChangeTarget::ConceptMeaning {
            concept: 3,
            meaning: 5,
        },
        event_id: id(40),
    };
    let wire_cause = serde_json::json!({
        "kind": "ConceptCorrected",
        "target": { "ConceptMeaning": { "concept": 3, "meaning": 5 } },
        "event_id": id(40),
    });
    // The topic context advance the correction causes: the domain golden.
    let advanced = DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
        schema_version: 1,
        topic_id: id(1),
        material_id: None,
        material_version: None,
        cause: Some(cause.clone()),
        advanced_by: id(3),
    });
    let recorded = record_of(&advanced, id(1));
    assert_eq!(
        recorded.header.payload,
        golden_bytes(include_str!(
            "../../domain/tests/golden/topic_context_advanced_concept_corrected.canonical.hex"
        ))
    );
    let wire = recorded_event_to_wire(&recorded).expect("concept correction carrier wire");
    assert_eq!(wire.kind, "TopicContextAdvanced");
    let fields = wire.payload.as_object().expect("payload fields");
    let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["advanced_by", "cause", "schema_version", "topic_id"]);
    assert_eq!(fields["cause"], wire_cause);
    let stored = recorded.header.payload.as_bytes();
    for needle in [
        "ConceptCorrected",
        "ConceptMeaning",
        "concept",
        "meaning",
        "event_id",
        "kind",
        "target",
    ] {
        assert!(contains(stored, needle.as_bytes()), "canonical {needle}");
    }
    assert!(!contains(stored, b"material_id"));
    let rebuilt = reconstruct_event(&wire.kind, &serde_json::json!({ "event": wire.payload }))
        .expect("carrier codec decodes");
    assert_eq!(rebuilt, advanced);
    verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
        .expect("canonical payload preserved");

    // The reconsideration opening the same cause records: the second golden.
    let opened = DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(
        ReconsiderationOpened {
            reconsideration: 1,
            topic_id: id(1),
            decision_id: id(2),
            official_version: 1,
            official_event_id: id(3),
            agreed_topic_version: 8,
            topic_version: 10,
            causes: vec![cause],
        },
    ));
    let recorded = record_of(&opened, official_stream_id(id(1)));
    assert_eq!(
        recorded.header.payload,
        golden_bytes(include_str!(
            "../../domain/tests/golden/agreement_reconsideration_opened_concept_corrected.canonical.hex"
        ))
    );
    let wire = recorded_event_to_wire(&recorded).expect("opening wire");
    assert_eq!(wire.kind, "Reconsideration");
    let opened_fields = wire.payload["ReconsiderationOpened"]
        .as_object()
        .expect("opening fields");
    assert_eq!(opened_fields["causes"], serde_json::json!([wire_cause]));
    let rebuilt = reconstruct_event(&wire.kind, &serde_json::json!({ "event": wire.payload }))
        .expect("opening codec decodes");
    assert_eq!(rebuilt, opened);
    verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
        .expect("canonical payload preserved");
}

#[test]
fn client_opinion_and_claim_interpretations_roundtrip_with_canonical_payload_keys() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        client_relay_stream_id, ClaimRecorded, ClaimReviewed, ClientChannel, ClientRelayEvent,
        ClientStatementCitation, ClientStatementKind, ClientStatementRecorded, ContentRef,
        ContributionForm, EpistemicState, MaterialCitation,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128, version: u64| ContentRef {
        content_id: id(n),
        version,
    };
    let citation = |n: u128| ClientStatementCitation {
        statement_id: id(n),
        version: 1,
    };

    // The entry 1 statement golden values with kind `Opinion`: the payload
    // keeps entry 1's key set, `kind` is the bare variant name and no
    // question is stored.
    let opinion = DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(
        ClientStatementRecorded {
            statement: 1,
            statement_id: id(2),
            topic_id: id(1),
            topic_version: 7,
            kind: ClientStatementKind::Opinion,
            quote: reference(6, 1),
            speaker: reference(7, 1),
            channel: ClientChannel::Email,
            source_time_micros: 1_762_128_000_000_000,
            recorder: id(4),
            changes: None,
            supersedes: None,
        },
    ));
    let recorded = record_of(&opinion, client_relay_stream_id(id(1)));
    assert_eq!(
        recorded.header.payload,
        golden_bytes(include_str!(
            "../../domain/tests/golden/client_relay_statement_recorded_opinion.canonical.hex"
        ))
    );
    let stored = recorded.header.payload.as_bytes();
    assert!(contains(stored, b"Opinion"));
    assert!(!contains(stored, b"question"));
    let wire = recorded_event_to_wire(&recorded).expect("client opinion wire");
    assert_eq!(wire.kind, "ClientRelay");
    let outer = wire.payload.as_object().expect("externally tagged event");
    assert_eq!(outer.len(), 1);
    let fields = outer["ClientStatementRecorded"]
        .as_object()
        .expect("client statement fields");
    let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "channel",
            "kind",
            "quote",
            "recorder",
            "source_time_micros",
            "speaker",
            "statement",
            "statement_id",
            "topic_id",
            "topic_version",
        ]
    );
    for key in &keys {
        assert!(contains(stored, key.as_bytes()), "canonical key {key}");
    }
    assert_eq!(fields["kind"], serde_json::json!("Opinion"));
    let metadata = serde_json::json!({ "event": wire.payload });
    let rebuilt = reconstruct_event("ClientRelay", &metadata).expect("client relay codec");
    assert_eq!(rebuilt, opinion);
    verify_reconstructed_event_payload("ClientRelay", &rebuilt, &recorded.header.payload)
        .expect("canonical payload preserved");

    // The workbench claim goldens with and without citations: `None` keeps
    // the existing bytes and has no `interprets` key; a citing record, a
    // replacing review and a clearing review (present-empty) carry the key
    // in both the payload and the canonical map.
    let claim = ClaimRecorded {
        proposal_origin: None,
        schema_version: 1,
        topic_id: id(1),
        claim_id: id(14),
        body: reference(15, 1),
        form: ContributionForm::Insight,
        state: EpistemicState::ConditionalAssumption,
        evidence: vec![MaterialCitation {
            material_id: id(9),
            version: 1,
        }],
        condition: Some(reference(16, 1)),
        scope: None,
        review_result: None,
        contributor: id(2),
        interprets: None,
    };
    let review = ClaimReviewed {
        schema_version: 1,
        topic_id: id(1),
        claim_id: id(14),
        state: EpistemicState::VerifiedFact,
        evidence: vec![MaterialCitation {
            material_id: id(9),
            version: 1,
        }],
        condition: Some(reference(16, 2)),
        result: reference(17, 1),
        reviewer: id(2),
        interprets: None,
    };
    let cases = [
        (
            DomainEvent::ClaimRecorded(claim.clone()),
            "ClaimRecorded",
            None,
            include_str!("../../domain/tests/golden/workbench_claim_recorded.canonical.hex"),
        ),
        (
            DomainEvent::ClaimRecorded(ClaimRecorded {
                interprets: Some(vec![citation(20), citation(21)]),
                ..claim
            }),
            "ClaimRecorded",
            Some(serde_json::json!([
                { "statement_id": id(20), "version": 1 },
                { "statement_id": id(21), "version": 1 },
            ])),
            include_str!(
                "../../domain/tests/golden/workbench_claim_recorded_interprets.canonical.hex"
            ),
        ),
        (
            DomainEvent::ClaimReviewed(review.clone()),
            "ClaimReviewed",
            None,
            include_str!("../../domain/tests/golden/workbench_claim_reviewed.canonical.hex"),
        ),
        (
            DomainEvent::ClaimReviewed(ClaimReviewed {
                interprets: Some(vec![citation(20)]),
                ..review.clone()
            }),
            "ClaimReviewed",
            Some(serde_json::json!([{ "statement_id": id(20), "version": 1 }])),
            include_str!(
                "../../domain/tests/golden/workbench_claim_reviewed_interprets.canonical.hex"
            ),
        ),
        (
            DomainEvent::ClaimReviewed(ClaimReviewed {
                interprets: Some(vec![]),
                ..review
            }),
            "ClaimReviewed",
            Some(serde_json::json!([])),
            include_str!(
                "../../domain/tests/golden/workbench_claim_reviewed_interprets_cleared.canonical.hex"
            ),
        ),
    ];
    for (domain, kind, interprets, golden) in cases {
        let recorded = record_of(&domain, id(14));
        assert_eq!(recorded.header.payload, golden_bytes(golden), "{kind}");
        let stored = recorded.header.payload.as_bytes();
        assert_eq!(contains(stored, b"interprets"), interprets.is_some());
        let wire = recorded_event_to_wire(&recorded).expect("claim wire");
        assert_eq!(wire.kind, kind);
        let fields = wire.payload.as_object().expect("claim fields");
        assert_eq!(fields.get("interprets"), interprets.as_ref(), "{kind}");
        // Every present payload key is a canonical key; absent options are
        // `null` in the payload and absent from the canonical map.
        for (key, value) in fields {
            if !value.is_null() {
                assert!(
                    contains(stored, key.as_bytes()),
                    "{kind}: canonical key {key}"
                );
            }
        }
        // Citations are canonical `{statement_id, version}` maps; a cleared
        // list encodes as present-empty.
        assert_eq!(
            contains(stored, b"statement_id"),
            interprets
                .as_ref()
                .is_some_and(|cited| cited != &serde_json::json!([])),
            "{kind}"
        );
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(kind, &metadata).expect("claim codec decodes");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload(kind, &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }
}

#[test]
fn generated_artifact_impact_lineage_roundtrips_through_the_wire_and_the_payload() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        generated_artifact_stream_id, ContentRef, DraftGenerated, DraftSection,
        GeneratedArtifactEvent, GeneratedArtifactKind, LineageEntry, LineageSource, LineageState,
        OmissionKind,
    };
    let id = Uuid::from_u128;
    let entry = |source| LineageEntry {
        section: DraftSection::PremisesAndEvidence,
        source,
        event_id: id(100),
        content: None,
        source_id: None,
        related_id: None,
        version: None,
        state: None,
        member: None,
        statement: None,
    };
    let draft = DraftGenerated {
        topic_id: id(1),
        version: 2,
        kind: GeneratedArtifactKind::Prd,
        generated_by: id(11),
        generated_topic_version: 9,
        official_event_id: id(100),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
        body: ContentRef {
            content_id: id(20),
            version: 1,
        },
        lineage: vec![
            LineageEntry {
                version: Some(1),
                ..entry(LineageSource::ImpactBasis)
            },
            LineageEntry {
                content: Some(ContentRef {
                    content_id: id(61),
                    version: 3,
                }),
                source_id: Some(id(62)),
                version: Some(3),
                ..entry(LineageSource::Invariant)
            },
            LineageEntry {
                state: Some(LineageState::Omitted {
                    kind: OmissionKind::Invariants,
                    count: 2,
                }),
                ..entry(LineageSource::Omission)
            },
            LineageEntry {
                source_id: Some(id(60)),
                related_id: Some(id(30)),
                version: Some(2),
                ..entry(LineageSource::ClientCitation)
            },
            LineageEntry {
                state: Some(LineageState::Omitted {
                    kind: OmissionKind::Citations,
                    count: 4,
                }),
                ..entry(LineageSource::Omission)
            },
        ],
    };
    let domain = DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft));
    let recorded = record_of(&domain, generated_artifact_stream_id(id(1)));
    let wire = recorded_event_to_wire(&recorded).expect("generated artifact wire");
    let fields = wire.payload["DraftGenerated"]["lineage"]
        .as_array()
        .expect("lineage");
    assert_eq!(fields[0]["source"], "ImpactBasis");
    assert_eq!(fields[1]["source"], "Invariant");
    assert_eq!(fields[3]["source"], "ClientCitation");
    assert_eq!(
        fields[2]["state"],
        serde_json::json!({ "Omitted": { "kind": "Invariants", "count": 2 } })
    );
    assert_eq!(
        fields[4]["state"],
        serde_json::json!({ "Omitted": { "kind": "Citations", "count": 4 } })
    );
    let metadata = serde_json::json!({ "event": wire.payload });
    let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("carrier codec decodes");
    assert_eq!(rebuilt, domain);
    verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
        .expect("canonical payload preserved");
}

#[test]
fn generated_artifact_update_and_mark_roundtrip_through_the_wire_and_the_payload() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        generated_artifact_stream_id, ArtifactVersionOfficialMarked, ContentRef, DraftPart,
        DraftPartsRegenerated, DraftSection, GeneratedArtifactEvent, GeneratedArtifactKind,
        LineageEntry, LineageSource, PartBasis, PartCause, PartCauseKind, DRAFT_SECTIONS,
    };
    let id = Uuid::from_u128;
    let basis = |rendered_version: u64| PartBasis {
        rendered_version,
        topic_version: 9 + rendered_version,
        official_event_id: id(100),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
    };
    let part = |section: DraftSection, rendered_version: u64| DraftPart {
        section,
        basis: basis(rendered_version),
        lineage: if section == DraftSection::Unconfirmed {
            Vec::new()
        } else {
            vec![LineageEntry {
                section,
                source: LineageSource::OfficialWording,
                event_id: id(100),
                content: Some(ContentRef {
                    content_id: id(21),
                    version: 1,
                }),
                source_id: None,
                related_id: None,
                version: Some(1),
                state: None,
                member: None,
                statement: None,
            }]
        },
    };
    let regenerated = DraftPartsRegenerated {
        topic_id: id(1),
        version: 2,
        base_version: 1,
        kind: GeneratedArtifactKind::Prd,
        regenerated_by: id(11),
        generated_topic_version: 11,
        body: ContentRef {
            content_id: id(26),
            version: 1,
        },
        parts: DRAFT_SECTIONS
            .iter()
            .map(|section| {
                part(
                    *section,
                    if *section == DraftSection::OpenDissent {
                        2
                    } else {
                        1
                    },
                )
            })
            .collect(),
        causes: vec![
            PartCause {
                section: DraftSection::OpenDissent,
                event_id: None,
                kind: PartCauseKind::InputsChanged,
            },
            PartCause {
                section: DraftSection::OpenDissent,
                event_id: Some(id(121)),
                kind: PartCauseKind::StatementSuperseded {
                    number: 1,
                    replacement: 2,
                },
            },
            PartCause {
                section: DraftSection::OpenDissent,
                event_id: Some(id(122)),
                kind: PartCauseKind::ConceptCorrected {
                    concept: 3,
                    meaning: 5,
                    from_version: 1,
                    to_version: 2,
                },
            },
        ],
    };
    let marked = ArtifactVersionOfficialMarked {
        topic_id: id(1),
        kind: GeneratedArtifactKind::Prd,
        version: 2,
        marked_by: id(11),
        marked_topic_version: 13,
    };
    for (event, tag) in [
        (
            GeneratedArtifactEvent::DraftPartsRegenerated(regenerated),
            "DraftPartsRegenerated",
        ),
        (
            GeneratedArtifactEvent::ArtifactVersionOfficialMarked(marked),
            "ArtifactVersionOfficialMarked",
        ),
    ] {
        let domain = DomainEvent::GeneratedArtifact(event);
        let recorded = record_of(&domain, generated_artifact_stream_id(id(1)));
        assert_eq!(
            recorded.header.payload,
            ideapot_application::canonicalize(&domain)
        );
        let wire = recorded_event_to_wire(&recorded).expect("generated artifact wire");
        assert_eq!(wire.kind, "GeneratedArtifact");
        let object = wire.payload.as_object().expect("externally tagged");
        assert_eq!(object.keys().collect::<Vec<_>>(), [tag]);
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("codec decodes");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }
    // The mark's canonical bytes are the static golden.
    let golden = DomainEvent::GeneratedArtifact(
        GeneratedArtifactEvent::ArtifactVersionOfficialMarked(ArtifactVersionOfficialMarked {
            topic_id: id(1),
            kind: GeneratedArtifactKind::Prd,
            version: 2,
            marked_by: id(11),
            marked_topic_version: 13,
        }),
    );
    assert_eq!(
        record_of(&golden, generated_artifact_stream_id(id(1)))
            .header
            .payload,
        golden_bytes(include_str!(
            "../../domain/tests/golden/artifact_version_official_marked.canonical.hex"
        ))
    );
}

/// The draft of the static `artifact_draft_generated` golden (a PRD).
fn golden_generated_draft() -> ideapot_application::DraftGenerated {
    use ideapot_application::{
        ContentRef, DraftGenerated, DraftSection, EpistemicState, GeneratedArtifactKind,
        LineageEntry, LineageSource, LineageState, ObjectionStatus, OmissionKind,
    };
    let id = Uuid::from_u128;
    let r = |n: u128, version: u64| ContentRef {
        content_id: id(n),
        version,
    };
    let entry = |section, source| LineageEntry {
        section,
        source,
        event_id: id(100),
        content: None,
        source_id: None,
        related_id: None,
        version: None,
        state: None,
        member: None,
        statement: None,
    };
    DraftGenerated {
        topic_id: id(1),
        version: 1,
        kind: GeneratedArtifactKind::Prd,
        generated_by: id(11),
        generated_topic_version: 9,
        official_event_id: id(100),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
        body: r(20, 1),
        lineage: vec![
            LineageEntry {
                content: Some(r(21, 1)),
                ..entry(
                    DraftSection::OfficialDecision,
                    LineageSource::OfficialWording,
                )
            },
            LineageEntry {
                member: Some(id(12)),
                statement: Some(id(13)),
                ..entry(
                    DraftSection::OfficialDecision,
                    LineageSource::OfficialAgreement,
                )
            },
            LineageEntry {
                content: Some(r(22, 1)),
                source_id: Some(id(30)),
                version: Some(2),
                state: Some(LineageState::Epistemic(EpistemicState::IfPremise)),
                ..entry(
                    DraftSection::PremisesAndEvidence,
                    LineageSource::PremiseClaim,
                )
            },
            LineageEntry {
                content: Some(r(23, 1)),
                source_id: Some(id(31)),
                version: Some(3),
                ..entry(DraftSection::PremisesAndEvidence, LineageSource::Evidence)
            },
            LineageEntry {
                content: Some(r(24, 1)),
                source_id: Some(id(32)),
                member: Some(id(14)),
                state: Some(LineageState::Objection(ObjectionStatus::Unresolved)),
                ..entry(DraftSection::OpenDissent, LineageSource::Objection)
            },
            LineageEntry {
                state: Some(LineageState::Omitted {
                    kind: OmissionKind::OpenPoints,
                    count: 3,
                }),
                ..entry(DraftSection::OpenDissent, LineageSource::Omission)
            },
            LineageEntry {
                state: Some(LineageState::Unconfirmed),
                ..entry(DraftSection::Unconfirmed, LineageSource::OfficialConditions)
            },
        ],
    }
}

#[test]
fn generated_artifact_draft_roundtrips_with_exact_payload_keys_and_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{generated_artifact_stream_id, GeneratedArtifactEvent};
    let id = Uuid::from_u128;
    let draft = golden_generated_draft();
    let domain = DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(draft));
    let recorded = record_of(&domain, generated_artifact_stream_id(id(1)));
    assert_eq!(
        recorded.header.payload,
        golden_bytes(include_str!(
            "../../domain/tests/golden/artifact_draft_generated.canonical.hex"
        ))
    );
    let wire = recorded_event_to_wire(&recorded).expect("generated artifact wire");
    assert_eq!(wire.kind, "GeneratedArtifact");
    let outer = wire.payload.as_object().expect("externally tagged event");
    assert_eq!(outer.len(), 1);
    let fields = outer["DraftGenerated"].as_object().expect("draft fields");
    let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "body",
            "generated_by",
            "generated_topic_version",
            "kind",
            "lineage",
            "official_event_id",
            "official_topic_version",
            "official_version",
            "topic_id",
            "version",
            "wording_version",
        ]
    );
    // No body text and no handle: references, ids and numbers only.
    assert_eq!(
        fields["body"],
        serde_json::json!({ "content_id": id(20), "version": 1 })
    );
    assert_eq!(fields["kind"].as_str(), Some("Prd"));
    let lineage = fields["lineage"].as_array().expect("lineage");
    assert_eq!(lineage.len(), 7);
    let mut lineage_keys: Vec<&str> = lineage[2]
        .as_object()
        .expect("entry")
        .keys()
        .map(String::as_str)
        .collect();
    lineage_keys.sort_unstable();
    assert_eq!(
        lineage_keys,
        [
            "content",
            "event_id",
            "member",
            "related_id",
            "section",
            "source",
            "source_id",
            "state",
            "statement",
            "version",
        ]
    );
    assert_eq!(
        lineage[2]["state"],
        serde_json::json!({ "Epistemic": "IfPremise" })
    );
    assert_eq!(
        lineage[5]["state"],
        serde_json::json!({ "Omitted": { "kind": "OpenPoints", "count": 3 } })
    );
    let metadata = serde_json::json!({ "event": wire.payload });
    let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("carrier codec decodes");
    assert_eq!(rebuilt, domain);
    verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
        .expect("canonical payload preserved");
}

#[test]
fn generated_artifact_kinds_roundtrip_for_draft_update_and_mark_and_the_new_goldens_replay() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        generated_artifact_stream_id, ArtifactVersionOfficialMarked, ContentRef, DraftGenerated,
        DraftPart, DraftPartsRegenerated, DraftSection, GeneratedArtifactEvent,
        GeneratedArtifactKind, LineageEntry, LineageSource, LineageState, PartBasis, PartCause,
        PartCauseKind, DRAFT_SECTIONS, GENERATED_ARTIFACT_KINDS,
    };
    let id = Uuid::from_u128;
    let r = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    let entry = |section, source| LineageEntry {
        section,
        source,
        event_id: id(100),
        content: None,
        source_id: None,
        related_id: None,
        version: None,
        state: None,
        member: None,
        statement: None,
    };
    let basis = |rendered_version: u64| PartBasis {
        rendered_version,
        topic_version: 9 + rendered_version,
        official_event_id: id(100),
        official_version: 1,
        wording_version: 1,
        official_topic_version: 7,
    };
    let part = |section: DraftSection, rendered_version: u64| DraftPart {
        section,
        basis: basis(rendered_version),
        lineage: vec![LineageEntry {
            content: Some(r(21)),
            version: Some(1),
            state: (section == DraftSection::Unconfirmed).then_some(LineageState::Unconfirmed),
            ..entry(section, LineageSource::OfficialWording)
        }],
    };
    let tags = ["Prd", "Ux", "Architecture", "Epic", "Story"];
    for (kind, tag) in GENERATED_ARTIFACT_KINDS.into_iter().zip(tags) {
        let draft = DraftGenerated {
            topic_id: id(1),
            version: 1,
            kind,
            generated_by: id(11),
            generated_topic_version: 9,
            official_event_id: id(100),
            official_version: 1,
            wording_version: 1,
            official_topic_version: 7,
            body: r(20),
            lineage: vec![LineageEntry {
                content: Some(r(21)),
                ..entry(
                    DraftSection::OfficialDecision,
                    LineageSource::OfficialWording,
                )
            }],
        };
        let regenerated = DraftPartsRegenerated {
            topic_id: id(1),
            version: 2,
            base_version: 1,
            kind,
            regenerated_by: id(11),
            generated_topic_version: 11,
            body: r(26),
            parts: DRAFT_SECTIONS
                .iter()
                .map(|section| {
                    part(
                        *section,
                        if *section == DraftSection::OpenDissent {
                            2
                        } else {
                            1
                        },
                    )
                })
                .collect(),
            causes: vec![PartCause {
                section: DraftSection::OpenDissent,
                event_id: None,
                kind: PartCauseKind::InputsChanged,
            }],
        };
        let marked = ArtifactVersionOfficialMarked {
            topic_id: id(1),
            kind,
            version: 2,
            marked_by: id(11),
            marked_topic_version: 13,
        };
        for (event, name) in [
            (
                GeneratedArtifactEvent::DraftGenerated(draft),
                "DraftGenerated",
            ),
            (
                GeneratedArtifactEvent::DraftPartsRegenerated(regenerated),
                "DraftPartsRegenerated",
            ),
            (
                GeneratedArtifactEvent::ArtifactVersionOfficialMarked(marked),
                "ArtifactVersionOfficialMarked",
            ),
        ] {
            let domain = DomainEvent::GeneratedArtifact(event);
            let recorded = record_of(&domain, generated_artifact_stream_id(id(1)));
            assert_eq!(
                recorded.header.payload,
                ideapot_application::canonicalize(&domain)
            );
            let wire = recorded_event_to_wire(&recorded).expect("generated artifact wire");
            assert_eq!(wire.payload[name]["kind"].as_str(), Some(tag), "{name}");
            let metadata = serde_json::json!({ "event": wire.payload });
            let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("codec decodes");
            assert_eq!(rebuilt, domain, "{kind:?} {name}");
            verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
                .expect("canonical payload preserved");
        }
    }
    // The four new kinds replay their own goldens, which differ from the PRD
    // golden only in the kind's tag; the PRD golden is the one test above.
    let goldens = [
        (
            GeneratedArtifactKind::Ux,
            include_str!("../../domain/tests/golden/artifact_draft_generated_ux.canonical.hex"),
        ),
        (
            GeneratedArtifactKind::Architecture,
            include_str!(
                "../../domain/tests/golden/artifact_draft_generated_architecture.canonical.hex"
            ),
        ),
        (
            GeneratedArtifactKind::Epic,
            include_str!("../../domain/tests/golden/artifact_draft_generated_epic.canonical.hex"),
        ),
        (
            GeneratedArtifactKind::Story,
            include_str!("../../domain/tests/golden/artifact_draft_generated_story.canonical.hex"),
        ),
    ];
    for (kind, hex) in goldens {
        let domain = DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(
            DraftGenerated {
                kind,
                ..golden_generated_draft()
            },
        ));
        let recorded = record_of(&domain, generated_artifact_stream_id(id(1)));
        assert_eq!(recorded.header.payload, golden_bytes(hex), "{kind:?}");
        let wire = recorded_event_to_wire(&recorded).expect("wire");
        let metadata = serde_json::json!({ "event": wire.payload });
        assert_eq!(
            reconstruct_event(&wire.kind, &metadata).expect("decodes"),
            domain
        );
    }
}

#[test]
fn concept_events_roundtrip_with_exact_payload_keys_and_the_three_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        concept_stream_id, ConceptCreated, ConceptEvent, ConceptSource, MeaningAdded,
        MeaningCorrected,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ideapot_application::ContentRef {
        content_id: id(n),
        version: 1,
    };
    let created = ConceptCreated {
        topic_id: id(1),
        topic_version: 9,
        concept: 1,
        meaning: 1,
        version: 1,
        term: reference(20),
        text: reference(21),
        author: id(11),
        sources: vec![
            ConceptSource::ClientStatement {
                statement: 3,
                version: 2,
            },
            ConceptSource::Material {
                material_id: id(30),
                version: 1,
            },
        ],
    };
    let added = MeaningAdded {
        topic_id: id(1),
        topic_version: 9,
        concept: 1,
        meaning: 2,
        version: 1,
        text: reference(22),
        author: id(12),
        sources: Vec::new(),
    };
    let corrected = MeaningCorrected {
        topic_id: id(1),
        topic_version: 10,
        concept: 1,
        meaning: 1,
        previous_version: 1,
        version: 2,
        text: reference(23),
        reason: reference(24),
        author: id(12),
        sources: vec![ConceptSource::Material {
            material_id: id(31),
            version: 4,
        }],
    };
    let cases = [
        (
            ConceptEvent::ConceptCreated(created),
            "ConceptCreated",
            include_str!("../../domain/tests/golden/concept_created.canonical.hex"),
            vec![
                "author",
                "concept",
                "meaning",
                "sources",
                "term",
                "text",
                "topic_id",
                "topic_version",
                "version",
            ],
        ),
        (
            ConceptEvent::MeaningAdded(added),
            "MeaningAdded",
            include_str!("../../domain/tests/golden/meaning_added.canonical.hex"),
            vec![
                "author",
                "concept",
                "meaning",
                "sources",
                "text",
                "topic_id",
                "topic_version",
                "version",
            ],
        ),
        (
            ConceptEvent::MeaningCorrected(corrected),
            "MeaningCorrected",
            include_str!("../../domain/tests/golden/meaning_corrected.canonical.hex"),
            vec![
                "author",
                "concept",
                "meaning",
                "previous_version",
                "reason",
                "sources",
                "text",
                "topic_id",
                "topic_version",
                "version",
            ],
        ),
    ];
    for (event, name, golden, expected_keys) in cases {
        let domain = DomainEvent::Concept(event);
        let recorded = record_of(&domain, concept_stream_id(id(1)));
        assert_eq!(recorded.header.payload, golden_bytes(golden), "{name}");
        let wire = recorded_event_to_wire(&recorded).expect("concept wire");
        assert_eq!(wire.kind, "Concept");
        let outer = wire.payload.as_object().expect("externally tagged event");
        assert_eq!(outer.len(), 1);
        let fields = outer[name].as_object().expect("event fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys, "{name}");
        // References, numbers and internal ids only: no text, no handle.
        assert_eq!(fields["text"]["version"], 1, "{name}");
        assert!(fields["text"]["content_id"].is_string(), "{name}");
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("carrier codec decodes");
        assert_eq!(rebuilt, domain, "{name}");
        verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }
    // Sources are tagged internal references.
    let sources = serde_json::to_value(
        &ConceptCreated {
            topic_id: id(1),
            topic_version: 9,
            concept: 1,
            meaning: 1,
            version: 1,
            term: reference(20),
            text: reference(21),
            author: id(11),
            sources: vec![ConceptSource::ClientStatement {
                statement: 3,
                version: 2,
            }],
        }
        .sources,
    )
    .unwrap();
    assert_eq!(
        sources,
        serde_json::json!([{ "ClientStatement": { "statement": 3, "version": 2 } }])
    );
}

#[test]
fn relation_and_link_events_roundtrip_with_exact_payload_keys_and_the_six_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        concept_stream_id, ConceptEvent, ConceptSource, LinkTarget, MeaningEnd,
        MeaningLinkCorrected, MeaningLinkRecorded, MeaningLinkRetracted, RelationCorrected,
        RelationRecorded, RelationRetracted, RelationType,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ideapot_application::ContentRef {
        content_id: id(n),
        version: 1,
    };
    let end = |concept, meaning, version| MeaningEnd {
        concept,
        meaning,
        version,
    };
    let source = ConceptSource::ClientStatement {
        statement: 3,
        version: 2,
    };
    // The same values the domain goldens were written from.
    let cases = [
        (
            ConceptEvent::RelationRecorded(RelationRecorded {
                topic_id: id(1),
                topic_version: 9,
                relation: 1,
                version: 1,
                from: end(1, 1, 1),
                to: end(2, 2, 1),
                relation_type: RelationType::DependsOn,
                condition: Some(reference(40)),
                author: id(11),
                sources: vec![source],
            }),
            "RelationRecorded",
            include_str!("../../domain/tests/golden/relation_recorded.canonical.hex"),
            vec![
                "author",
                "condition",
                "from",
                "relation",
                "relation_type",
                "sources",
                "to",
                "topic_id",
                "topic_version",
                "version",
            ],
        ),
        (
            ConceptEvent::RelationCorrected(RelationCorrected {
                topic_id: id(1),
                topic_version: 10,
                relation: 1,
                previous_version: 1,
                version: 2,
                from: end(1, 1, 1),
                to: end(2, 2, 1),
                relation_type: RelationType::Disputes,
                condition: None,
                reason: reference(41),
                author: id(12),
                sources: Vec::new(),
            }),
            "RelationCorrected",
            include_str!("../../domain/tests/golden/relation_corrected.canonical.hex"),
            vec![
                "author",
                "condition",
                "from",
                "previous_version",
                "reason",
                "relation",
                "relation_type",
                "sources",
                "to",
                "topic_id",
                "topic_version",
                "version",
            ],
        ),
        (
            ConceptEvent::RelationRetracted(RelationRetracted {
                topic_id: id(1),
                topic_version: 11,
                relation: 1,
                previous_version: 2,
                reason: reference(42),
                author: id(11),
            }),
            "RelationRetracted",
            include_str!("../../domain/tests/golden/relation_retracted.canonical.hex"),
            vec![
                "author",
                "previous_version",
                "reason",
                "relation",
                "topic_id",
                "topic_version",
            ],
        ),
        (
            ConceptEvent::MeaningLinkRecorded(MeaningLinkRecorded {
                topic_id: id(1),
                topic_version: 9,
                link_id: id(600),
                version: 1,
                meaning: end(1, 1, 1),
                target: LinkTarget::Claim {
                    claim_id: id(500),
                    version: 2,
                },
                condition: Some(reference(43)),
                author: id(11),
                sources: vec![source],
            }),
            "MeaningLinkRecorded",
            include_str!("../../domain/tests/golden/meaning_link_recorded.canonical.hex"),
            vec![
                "author",
                "condition",
                "link_id",
                "meaning",
                "sources",
                "target",
                "topic_id",
                "topic_version",
                "version",
            ],
        ),
        (
            ConceptEvent::MeaningLinkCorrected(MeaningLinkCorrected {
                topic_id: id(1),
                topic_version: 10,
                link_id: id(600),
                previous_version: 1,
                version: 2,
                meaning: end(1, 1, 1),
                target: LinkTarget::Official {
                    official_version: 2,
                    wording_version: 3,
                    topic_version: 8,
                },
                condition: None,
                reason: reference(44),
                author: id(12),
                sources: Vec::new(),
            }),
            "MeaningLinkCorrected",
            include_str!("../../domain/tests/golden/meaning_link_corrected.canonical.hex"),
            vec![
                "author",
                "condition",
                "link_id",
                "meaning",
                "previous_version",
                "reason",
                "sources",
                "target",
                "topic_id",
                "topic_version",
                "version",
            ],
        ),
        (
            ConceptEvent::MeaningLinkRetracted(MeaningLinkRetracted {
                topic_id: id(1),
                topic_version: 11,
                link_id: id(600),
                previous_version: 2,
                reason: reference(45),
                author: id(11),
            }),
            "MeaningLinkRetracted",
            include_str!("../../domain/tests/golden/meaning_link_retracted.canonical.hex"),
            vec![
                "author",
                "link_id",
                "previous_version",
                "reason",
                "topic_id",
                "topic_version",
            ],
        ),
    ];
    for (event, name, golden, expected_keys) in cases {
        let domain = DomainEvent::Concept(event);
        let recorded = record_of(&domain, concept_stream_id(id(1)));
        assert_eq!(recorded.header.payload, golden_bytes(golden), "{name}");
        let wire = recorded_event_to_wire(&recorded).expect("concept wire");
        assert_eq!(wire.kind, "Concept");
        let outer = wire.payload.as_object().expect("externally tagged event");
        assert_eq!(outer.len(), 1);
        let fields = outer[name].as_object().expect("event fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys, "{name}");
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("carrier codec decodes");
        assert_eq!(rebuilt, domain, "{name}");
        verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }
    // A link target is a tagged internal reference with no text.
    let target = serde_json::to_value(LinkTarget::Statement {
        statement: 3,
        version: 2,
    })
    .unwrap();
    assert_eq!(
        target,
        serde_json::json!({ "Statement": { "statement": 3, "version": 2 } })
    );
}

#[test]
fn delivery_events_roundtrip_with_exact_payload_keys_and_the_three_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        delivery_stream_id, DeliveryEvent, ExportInput, ExportedItem, ExportedMeaning,
        GeneratedArtifactKind, HandoffDeliveryConfirmed, HandoffExported, HandoffRedeliveryLinked,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ideapot_application::ContentRef {
        content_id: id(n),
        version: 1,
    };
    let sha = "b28f5d30a1c94e7766d0f3c82e1b45a9d7f06c3e8a512b94c0d7e3f1a6b8e1d6";
    // The fixtures of the static domain goldens.
    let exported = HandoffExported {
        export: 1,
        topic_id: id(1),
        exported_by: id(11),
        topic_version: 9,
        schema_version: 1,
        bundle_sha256: sha.to_owned(),
        bundle: reference(20),
        target: reference(21),
        purpose: reference(22),
        items: vec![
            ExportedItem::OfficialRecord {
                official_version: 2,
                official_event_id: id(100),
            },
            ExportedItem::ArtifactDraft {
                kind: GeneratedArtifactKind::Prd,
                version: 3,
                draft_event_id: id(101),
            },
            ExportedItem::Concept {
                concept: 4,
                meanings: vec![
                    ExportedMeaning {
                        meaning: 5,
                        version: 1,
                    },
                    ExportedMeaning {
                        meaning: 7,
                        version: 2,
                    },
                ],
            },
            ExportedItem::Relation {
                relation: 6,
                version: 1,
            },
        ],
        inputs: vec![
            ExportInput {
                event_id: id(100),
                content: Some(reference(30)),
            },
            ExportInput {
                event_id: id(101),
                content: None,
            },
        ],
    };
    let confirmed = HandoffDeliveryConfirmed {
        delivery: 1,
        export: 1,
        export_event_id: id(200),
        topic_id: id(1),
        bundle_sha256: sha.to_owned(),
        confirmed_by: id(12),
        delivered_on_micros: 1_719_360_000_000_000,
        topic_version: 9,
    };
    let linked = HandoffRedeliveryLinked {
        topic_id: id(1),
        topic_version: 9,
        export: 2,
        previous_export: 1,
        previous_bundle_sha256: sha.to_owned(),
        linked_by: id(11),
    };
    let cases = [
        (
            DeliveryEvent::HandoffExported(exported.clone()),
            "HandoffExported",
            include_str!("../../domain/tests/golden/handoff_exported.canonical.hex"),
            vec![
                "bundle",
                "bundle_sha256",
                "export",
                "exported_by",
                "inputs",
                "items",
                "purpose",
                "schema_version",
                "target",
                "topic_id",
                "topic_version",
            ],
        ),
        (
            DeliveryEvent::HandoffDeliveryConfirmed(confirmed.clone()),
            "HandoffDeliveryConfirmed",
            include_str!("../../domain/tests/golden/handoff_delivery_confirmed.canonical.hex"),
            vec![
                "bundle_sha256",
                "confirmed_by",
                "delivered_on_micros",
                "delivery",
                "export",
                "export_event_id",
                "topic_id",
                "topic_version",
            ],
        ),
        (
            DeliveryEvent::HandoffRedeliveryLinked(linked.clone()),
            "HandoffRedeliveryLinked",
            include_str!(
                "../../domain/tests/golden/delivery_handoff_redelivery_linked.canonical.hex"
            ),
            vec![
                "export",
                "linked_by",
                "previous_bundle_sha256",
                "previous_export",
                "topic_id",
                "topic_version",
            ],
        ),
    ];
    for (event, name, golden, expected_keys) in cases {
        let domain = DomainEvent::Delivery(event);
        let recorded = record_of(&domain, delivery_stream_id(id(1)));
        assert_eq!(recorded.header.payload, golden_bytes(golden), "{name}");
        let wire = recorded_event_to_wire(&recorded).expect("delivery wire");
        assert_eq!(wire.kind, "Delivery");
        let outer = wire.payload.as_object().expect("externally tagged event");
        assert_eq!(outer.len(), 1);
        let fields = outer[name].as_object().expect("event fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys, "{name}");
        // A digest, numbers, references and internal ids only: no text.
        assert_eq!(
            fields
                .get("bundle_sha256")
                .or_else(|| fields.get("previous_bundle_sha256")),
            Some(&serde_json::json!(sha)),
            "{name}"
        );
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("carrier codec decodes");
        assert_eq!(rebuilt, domain, "{name}");
        verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
    }

    // Items and inputs are tagged internal references with their versions.
    let wire = recorded_event_to_wire(&record_of(
        &DomainEvent::Delivery(DeliveryEvent::HandoffExported(exported.clone())),
        delivery_stream_id(id(1)),
    ))
    .expect("delivery wire");
    let fields = &wire.payload["HandoffExported"];
    assert_eq!(
        fields["items"],
        serde_json::json!([
            { "OfficialRecord": { "official_version": 2, "official_event_id": id(100) } },
            { "ArtifactDraft": { "kind": "Prd", "version": 3, "draft_event_id": id(101) } },
            { "Concept": { "concept": 4, "meanings": [
                { "meaning": 5, "version": 1 },
                { "meaning": 7, "version": 2 },
            ] } },
            { "Relation": { "relation": 6, "version": 1 } },
        ])
    );
    assert_eq!(
        fields["inputs"],
        serde_json::json!([
            { "event_id": id(100), "content": { "content_id": id(30), "version": 1 } },
            { "event_id": id(101), "content": null },
        ])
    );
    assert_eq!(fields["target"]["content_id"], id(21).to_string());

    // An unknown variant, a missing field or a wrong type is an error, never
    // a skipped event.
    let mut missing = serde_json::to_value(&confirmed).expect("serializes");
    missing
        .as_object_mut()
        .expect("fields")
        .remove("export_event_id")
        .expect("the field was present");
    let mut wrong_type = serde_json::to_value(&confirmed).expect("serializes");
    wrong_type["delivery"] = serde_json::json!("one");
    let mut missing_link = serde_json::to_value(&linked).expect("serializes");
    missing_link
        .as_object_mut()
        .expect("fields")
        .remove("previous_export")
        .expect("the field was present");
    let mut wrong_link = serde_json::to_value(&linked).expect("serializes");
    wrong_link["export"] = serde_json::json!("two");
    for malformed in [
        serde_json::json!({ "event": { "HandoffSent": serde_json::to_value(&confirmed).unwrap() } }),
        serde_json::json!({ "event": { "HandoffDeliveryConfirmed": missing } }),
        serde_json::json!({ "event": { "HandoffDeliveryConfirmed": wrong_type } }),
        serde_json::json!({ "event": { "HandoffRedeliveryLinked": missing_link } }),
        serde_json::json!({ "event": { "HandoffRedeliveryLinked": wrong_link } }),
        serde_json::json!({ "event": "HandoffExported" }),
        serde_json::json!({ "not_event": {} }),
    ] {
        assert!(
            reconstruct_event("Delivery", &malformed).is_err(),
            "{malformed}"
        );
    }
    // The concept codec does not accept a delivery payload.
    let metadata = serde_json::json!({ "event": wire.payload });
    assert!(reconstruct_event("Concept", &metadata).is_err());
    // Metadata that diverges from the stored bytes of the same export is
    // refused.
    let stored = record_of(
        &DomainEvent::Delivery(DeliveryEvent::HandoffExported(exported.clone())),
        delivery_stream_id(id(1)),
    );
    let altered = DomainEvent::Delivery(DeliveryEvent::HandoffExported(HandoffExported {
        topic_version: 10,
        ..exported
    }));
    assert!(
        verify_reconstructed_event_payload("Delivery", &altered, &stored.header.payload).is_err()
    );
}

#[test]
fn connector_scope_events_roundtrip_with_exact_payload_keys_and_the_two_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        connector_scope_stream_id, ConnectorKind, ConnectorScopeEvent, ConnectorScopeGranted,
        ConnectorScopeRevoked, ContentRef, WebScope,
    };
    let id = Uuid::from_u128;
    let scope = WebScope::new("http://connector-fake:8090", Some("/docs/scoped/"))
        .expect("a valid web scope");
    // The fixtures of the static domain goldens.
    let granted = ConnectorScopeEvent::ConnectorScopeGranted(ConnectorScopeGranted {
        topic_id: id(1),
        grant_id: id(2),
        connection: "fake-docs".to_owned(),
        kind: ConnectorKind::Web,
        scope: ContentRef {
            content_id: id(3),
            version: 1,
        },
        scope_sha256: scope.digest(),
        granted_by: id(4),
    });
    let revoked = ConnectorScopeEvent::ConnectorScopeRevoked(ConnectorScopeRevoked {
        topic_id: id(1),
        grant_id: id(2),
        revoked_by: id(4),
    });
    let cases = [
        (
            granted,
            "ConnectorScopeGranted",
            include_str!("../../domain/tests/golden/connector_scope_granted.canonical.hex"),
            vec![
                "connection",
                "grant_id",
                "granted_by",
                "kind",
                "scope",
                "scope_sha256",
                "topic_id",
            ],
        ),
        (
            revoked,
            "ConnectorScopeRevoked",
            include_str!("../../domain/tests/golden/connector_scope_revoked.canonical.hex"),
            vec!["grant_id", "revoked_by", "topic_id"],
        ),
    ];
    for (event, name, golden, expected_keys) in cases {
        let domain = DomainEvent::ConnectorScope(event);
        let recorded = record_of(&domain, connector_scope_stream_id(id(1)));
        assert_eq!(recorded.header.payload, golden_bytes(golden), "{name}");
        let wire = recorded_event_to_wire(&recorded).expect("connector scope wire");
        assert_eq!(wire.kind, "ConnectorScope");
        let outer = wire.payload.as_object().expect("externally tagged event");
        assert_eq!(outer.len(), 1);
        let fields = outer[name].as_object().expect("event fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys, "{name}");
        if name == "ConnectorScopeGranted" {
            // The digest is the text form, the scope a content reference.
            assert_eq!(fields["scope_sha256"], scope.digest().to_string());
            assert_eq!(fields["scope"]["content_id"], id(3).to_string());
        }
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(&wire.kind, &metadata).expect("carrier codec decodes");
        assert_eq!(rebuilt, domain, "{name}");
        verify_reconstructed_event_payload(&wire.kind, &rebuilt, &recorded.header.payload)
            .expect("canonical payload preserved");
        // Another aggregate's codec does not accept the payload.
        assert!(reconstruct_event("Delivery", &metadata).is_err(), "{name}");
    }
    // An unknown variant or a bad digest is an error, never a skipped event.
    for malformed in [
        serde_json::json!({ "event": { "ConnectorScopeChanged": {} } }),
        serde_json::json!({ "event": { "ConnectorScopeRevoked": { "topic_id": id(1) } } }),
        serde_json::json!({ "event": { "ConnectorScopeGranted": {
            "topic_id": id(1), "grant_id": id(2), "connection": "fake-docs", "kind": "Web",
            "scope": { "content_id": id(3), "version": 1 },
            "scope_sha256": "not-a-digest", "granted_by": id(4),
        } } }),
    ] {
        assert!(
            reconstruct_event("ConnectorScope", &malformed).is_err(),
            "{malformed}"
        );
    }
}

#[test]
fn online_material_registrations_roundtrip_the_ledger_codec_with_connector_payload_keys() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        ConnectorIssue, ConnectorKind, ConnectorSource, ConnectorVersion, ContentDigest,
        ContentRef, MaterialAudience, MaterialRegistered, OnlineFormat, SourceBoundary,
    };
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let registered = |failed: bool| MaterialRegistered {
        schema_version: 1,
        material_id: Uuid::from_u128(9),
        topic_id: Uuid::from_u128(1),
        title: reference(10),
        body: reference(11),
        original_location: Some(reference(12)),
        source_revision: (!failed).then(|| reference(13)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: Uuid::from_u128(3),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            kind: ConnectorKind::Web,
            connection: "fake-docs".into(),
            provider: reference(14),
            boundary: SourceBoundary::ConnectionInternal,
            collected_at_micros: 1_700_000_000_000_000,
            version: (!failed).then_some(ConnectorVersion::ETag),
            format: (!failed).then_some(OnlineFormat::Markdown),
            body_sha256: (!failed).then(|| ContentDigest::of(b"text")),
            issue: failed.then_some(ConnectorIssue::TimedOut),
            revision: None,
            grant: None,
            git: None,
            conversation: None,
        }),
    };
    for failed in [false, true] {
        let domain = DomainEvent::MaterialRegistered(registered(failed));
        let recorded = record_of(&domain, Uuid::from_u128(9));
        let wire = recorded_event_to_wire(&recorded).expect("translates");
        assert_eq!(wire.kind, "MaterialRegistered");
        let connector = &wire.payload["connector"];
        assert_eq!(connector["connection"], "fake-docs");
        assert_eq!(connector.get("issue").is_some(), failed);
        assert_eq!(!connector["body_sha256"].is_null(), !failed);
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event("MaterialRegistered", &metadata).expect("decodes");
        assert_eq!(rebuilt, domain);
        verify_reconstructed_event_payload(
            "MaterialRegistered",
            &rebuilt,
            &recorded.header.payload,
        )
        .expect("rebuilt connector event keeps its canonical bytes");
    }
    // A material without a connector carries no `connector` key at all.
    let mut plain = registered(false);
    plain.connector = None;
    plain.source_revision = None;
    let wire = recorded_event_to_wire(&record_of(
        &DomainEvent::MaterialRegistered(plain),
        Uuid::from_u128(9),
    ))
    .expect("translates");
    assert!(wire.payload.get("connector").is_none());
}

#[test]
fn online_material_revisions_roundtrip_and_corrupt_connector_payloads_do_not_decode() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        ConnectorKind, ConnectorSource, ConnectorVersion, ContentDigest, ContentRef,
        MaterialRegistered, MaterialRevised, OnlineFormat, SourceBoundary,
    };
    let reference = |n: u128| ContentRef {
        content_id: Uuid::from_u128(n),
        version: 1,
    };
    let revised = |connector: Option<ConnectorSource>| MaterialRevised {
        schema_version: 1,
        material_id: Uuid::from_u128(9),
        topic_id: Uuid::from_u128(1),
        version: 2,
        body: reference(20),
        reason: reference(21),
        revised_by: Uuid::from_u128(3),
        attachment: None,
        connector,
    };
    let source = ConnectorSource {
        kind: ConnectorKind::Web,
        connection: "fake-docs".into(),
        provider: reference(22),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_000_000_000,
        version: Some(ConnectorVersion::ETag),
        format: Some(OnlineFormat::Markdown),
        body_sha256: Some(ContentDigest::of(b"again")),
        issue: None,
        revision: Some(reference(23)),
        grant: Some(Uuid::from_u128(77)),
        git: None,
        conversation: None,
    };
    let domain = DomainEvent::MaterialRevised(revised(Some(source.clone())));
    let recorded = record_of(&domain, Uuid::from_u128(9));
    let wire = recorded_event_to_wire(&recorded).expect("translates");
    assert_eq!(wire.kind, "MaterialRevised");
    assert_eq!(wire.payload["connector"]["connection"], "fake-docs");
    assert!(wire.payload["connector"].get("issue").is_none());
    let metadata = serde_json::json!({ "event": wire.payload });
    let rebuilt = reconstruct_event("MaterialRevised", &metadata).expect("decodes");
    assert_eq!(rebuilt, domain);
    verify_reconstructed_event_payload("MaterialRevised", &rebuilt, &recorded.header.payload)
        .expect("rebuilt revision keeps its canonical bytes");
    // A pasted revision carries no `connector` key at all.
    let plain = recorded_event_to_wire(&record_of(
        &DomainEvent::MaterialRevised(revised(None)),
        Uuid::from_u128(9),
    ))
    .expect("translates");
    assert!(plain.payload.get("connector").is_none());
    // A stored revision whose source carries a failure, or whose source lost
    // its version marker, is corrupt: it does not decode, and the error
    // names no stored value.
    for (name, mut payload) in [
        (
            "with issue",
            serde_json::json!({ "event": metadata["event"].clone() }),
        ),
        (
            "without marker",
            serde_json::json!({ "event": metadata["event"].clone() }),
        ),
    ] {
        match name {
            "with issue" => payload["event"]["connector"]["issue"] = "NotFound".into(),
            _ => payload["event"]["connector"]["revision"] = serde_json::json!(null),
        }
        let error = reconstruct_event("MaterialRevised", &payload).expect_err(name);
        assert!(
            error.contains("an online material record is inconsistent"),
            "{name}: {error}"
        );
        assert!(!error.contains("fake-docs"), "{name}: {error}");
    }
    // The same for a registration, including a stored `ConnectionNotConfigured`.
    let registered = MaterialRegistered {
        schema_version: 1,
        material_id: Uuid::from_u128(9),
        topic_id: Uuid::from_u128(1),
        title: reference(10),
        body: reference(11),
        original_location: Some(reference(12)),
        source_revision: None,
        authored_at_micros: None,
        audience: ideapot_application::MaterialAudience::Registrant,
        registered_by: Uuid::from_u128(3),
        attachment: None,
        offline: None,
        connector: Some(ConnectorSource {
            version: None,
            format: None,
            body_sha256: None,
            issue: Some(ideapot_application::ConnectorIssue::TimedOut),
            revision: None,
            ..source
        }),
    };
    let wire = recorded_event_to_wire(&record_of(
        &DomainEvent::MaterialRegistered(registered),
        Uuid::from_u128(9),
    ))
    .expect("translates");
    let mut payload = serde_json::json!({ "event": wire.payload });
    assert!(reconstruct_event("MaterialRegistered", &payload).is_ok());
    payload["event"]["connector"]["issue"] = "ConnectionNotConfigured".into();
    let error = reconstruct_event("MaterialRegistered", &payload).expect_err("not stored");
    assert!(
        error.contains("an online material record is inconsistent"),
        "{error}"
    );
    payload["event"]["connector"]["issue"] = "TimedOut".into();
    payload["event"]["audience"] = "TopicMembers".into();
    assert!(reconstruct_event("MaterialRegistered", &payload).is_err());
}

#[test]
fn refresh_facts_roundtrip_the_ledger_codec_with_exact_payload_keys_and_the_three_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        ConnectorKind, ConnectorSource, ConnectorVersion, ContentDigest, ContentRef,
        MaterialAccessRestored, MaterialRevised, MaterialUpstreamChanged, OnlineFormat,
        SourceBoundary,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    let source = |marker: u128, collected_at_micros: i64| ConnectorSource {
        kind: ConnectorKind::Web,
        connection: "fake-docs".into(),
        provider: reference(52),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros,
        version: Some(ConnectorVersion::ContentDigest),
        format: Some(OnlineFormat::PlainText),
        body_sha256: Some(ContentDigest::of(b"newer\n")),
        issue: None,
        revision: Some(reference(marker)),
        grant: None,
        git: None,
        conversation: None,
    };
    // The fixtures of the static domain goldens.
    let observed = MaterialUpstreamChanged {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        observed_by: id(2),
        compared_version: 1,
        body: reference(54),
        connector: source(53, 1_700_000_100_000_000),
        reviewed_at_source: None,
    };
    let restored = MaterialAccessRestored {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        restored_by: id(2),
    };
    let adopted = MaterialRevised {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        version: 2,
        body: reference(55),
        reason: reference(56),
        revised_by: id(2),
        attachment: None,
        connector: Some(source(57, 1_700_000_200_000_000)),
    };
    let cases = [
        (
            DomainEvent::MaterialUpstreamChanged(observed.clone()),
            "MaterialUpstreamChanged",
            include_str!("../../domain/tests/golden/material_upstream_changed_web.canonical.hex"),
            vec![
                "body",
                "compared_version",
                "connector",
                "material_id",
                "observed_by",
                "schema_version",
                "topic_id",
            ],
        ),
        (
            DomainEvent::MaterialAccessRestored(restored),
            "MaterialAccessRestored",
            include_str!("../../domain/tests/golden/material_access_restored.canonical.hex"),
            vec!["material_id", "restored_by", "schema_version", "topic_id"],
        ),
        (
            DomainEvent::MaterialRevised(adopted),
            "MaterialRevised",
            include_str!("../../domain/tests/golden/material_revised_web_adopted.canonical.hex"),
            vec![
                "body",
                "connector",
                "material_id",
                "reason",
                "revised_by",
                "schema_version",
                "topic_id",
                "version",
            ],
        ),
    ];
    for (domain, kind, golden, expected_keys) in cases {
        let recorded = record_of(&domain, id(9));
        assert_eq!(recorded.header.payload, golden_bytes(golden), "{kind}");
        let wire = recorded_event_to_wire(&recorded).expect("translates");
        assert_eq!(wire.kind, kind);
        let fields = wire.payload.as_object().expect("event fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys, "{kind}");
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(kind, &metadata).expect("decodes");
        assert_eq!(rebuilt, domain, "{kind}");
        verify_reconstructed_event_payload(kind, &rebuilt, &recorded.header.payload)
            .expect("rebuilt event keeps its canonical bytes");
    }
    // The observed marker rides inside the connector, never beside it.
    let wire = recorded_event_to_wire(&record_of(
        &DomainEvent::MaterialUpstreamChanged(observed.clone()),
        id(9),
    ))
    .expect("translates");
    assert_eq!(
        wire.payload["connector"]["revision"]["content_id"],
        id(53).to_string()
    );
    assert!(wire.payload.get("source_revision").is_none());

    // A stored observation that is not a fetched newer document is corrupt:
    // it does not decode, and the error names no stored value.
    let metadata = serde_json::json!({ "event": wire.payload });
    macro_rules! rejects {
        ($name:expr, $p:ident => $edit:expr) => {{
            let mut $p = metadata.clone();
            $edit;
            let error = reconstruct_event("MaterialUpstreamChanged", &$p).expect_err($name);
            assert!(
                error.contains("an online material record is inconsistent"),
                "{}: {error}",
                $name
            );
            assert!(!error.contains("Not Valid"), "{}: {error}", $name);
        }};
    }
    rejects!("with issue", p => p["event"]["connector"]["issue"] = "NotFound".into());
    rejects!("without digest", p => p["event"]["connector"]["body_sha256"] = serde_json::json!(null));
    rejects!("without marker", p => p["event"]["connector"]["revision"] = serde_json::json!(null));
    rejects!("compared version zero", p => p["event"]["compared_version"] = 0.into());
    rejects!("another connection spelling", p => p["event"]["connector"]["connection"] = "Not Valid".into());
    // Another kind's codec does not accept either payload.
    assert!(reconstruct_event("MaterialAccessLost", &metadata).is_err());
    assert!(reconstruct_event("MaterialAccessRestored", &metadata).is_err());
}

#[test]
fn git_version_facts_roundtrip_the_ledger_codec_with_the_three_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        ConnectorKind, ConnectorSource, ConnectorVersion, ContentDigest, ContentRef, GitObjectId,
        GitPin, GitReference, GitSource, MaterialRevised, MaterialUpstreamChanged, OnlineFormat,
        ReviewedAtSource, SourceBoundary,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    let git_id = |digit: &str| GitObjectId::parse(&digit.repeat(40)).expect("a git object id");
    // The fixtures of the static domain goldens.
    let source = |body: &[u8], commit: &str, marker: u128| ConnectorSource {
        kind: ConnectorKind::Git,
        connection: "fake-git".into(),
        provider: reference(52),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_100_000_000,
        version: Some(ConnectorVersion::GitCommit),
        format: Some(OnlineFormat::Markdown),
        body_sha256: Some(ContentDigest::of(body)),
        issue: None,
        revision: Some(reference(marker)),
        grant: Some(id(70)),
        git: Some(GitSource {
            reference: GitReference::Branch(reference(61)),
            pin: Some(GitPin {
                commit: git_id(commit),
                blob: git_id("9"),
                committed_at_micros: 1_700_000_050_000_000,
            }),
        }),
        conversation: None,
    };
    let newer = MaterialUpstreamChanged {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        observed_by: id(2),
        compared_version: 1,
        body: reference(54),
        connector: source(b"newer\n", "b", 63),
        reviewed_at_source: Some(ReviewedAtSource::Reachable),
    };
    let unavailable = MaterialUpstreamChanged {
        body: reference(66),
        connector: source(b"first\n", "c", 65),
        reviewed_at_source: Some(ReviewedAtSource::Unavailable),
        ..newer.clone()
    };
    let adopted = MaterialRevised {
        schema_version: 1,
        material_id: id(9),
        topic_id: id(1),
        version: 2,
        body: reference(55),
        reason: reference(56),
        revised_by: id(2),
        attachment: None,
        connector: Some(source(b"newer\n", "b", 67)),
    };
    let observed_keys = vec![
        "body",
        "compared_version",
        "connector",
        "material_id",
        "observed_by",
        "reviewed_at_source",
        "schema_version",
        "topic_id",
    ];
    let cases = [
        (
            DomainEvent::MaterialUpstreamChanged(newer.clone()),
            "MaterialUpstreamChanged",
            include_str!("../../domain/tests/golden/material_upstream_changed_git.canonical.hex"),
            observed_keys.clone(),
        ),
        (
            DomainEvent::MaterialUpstreamChanged(unavailable.clone()),
            "MaterialUpstreamChanged",
            include_str!(
                "../../domain/tests/golden/material_upstream_changed_git_unavailable.canonical.hex"
            ),
            observed_keys,
        ),
        (
            DomainEvent::MaterialRevised(adopted),
            "MaterialRevised",
            include_str!("../../domain/tests/golden/material_revised_git_adopted.canonical.hex"),
            vec![
                "body",
                "connector",
                "material_id",
                "reason",
                "revised_by",
                "schema_version",
                "topic_id",
                "version",
            ],
        ),
    ];
    for (domain, kind, golden, expected_keys) in cases {
        let recorded = record_of(&domain, id(9));
        assert_eq!(recorded.header.payload, golden_bytes(golden), "{kind}");
        let wire = recorded_event_to_wire(&recorded).expect("translates");
        assert_eq!(wire.kind, kind);
        let fields = wire.payload.as_object().expect("event fields");
        let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        keys.sort_unstable();
        assert_eq!(keys, expected_keys, "{kind}");
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(kind, &metadata).expect("decodes");
        assert_eq!(rebuilt, domain, "{kind}");
        verify_reconstructed_event_payload(kind, &rebuilt, &recorded.header.payload)
            .expect("rebuilt event keeps its canonical bytes");
    }

    // A stored observation that does not belong to a tracked branch is
    // corrupt: it does not decode, and the error names no stored value.
    let stored = |event: &MaterialUpstreamChanged| {
        let wire = recorded_event_to_wire(&record_of(
            &DomainEvent::MaterialUpstreamChanged(event.clone()),
            id(9),
        ))
        .expect("translates");
        serde_json::json!({ "event": wire.payload })
    };
    let metadata = stored(&unavailable);
    macro_rules! rejects {
        ($name:expr, $p:ident => $edit:expr) => {{
            let mut $p = metadata.clone();
            $edit;
            let error = reconstruct_event("MaterialUpstreamChanged", &$p).expect_err($name);
            assert!(
                error.contains("an online material record is inconsistent"),
                "{}: {error}",
                $name
            );
        }};
    }
    rejects!("no reviewed state", p => p["event"]["reviewed_at_source"] = serde_json::json!(null));
    rejects!("a tag", p => {
        let branch = p["event"]["connector"]["git"]["reference"]["Branch"].clone();
        p["event"]["connector"]["git"]["reference"] = serde_json::json!({ "Tag": branch });
    });
    rejects!("no pin", p => p["event"]["connector"]["git"]["pin"] = serde_json::json!(null));
    rejects!("no git part", p => p["event"]["connector"]["git"] = serde_json::json!(null));
    let web_marker = {
        let mut web = stored(&newer);
        web["event"]["connector"]["kind"] = "Web".into();
        web["event"]["connector"]["git"] = serde_json::json!(null);
        web["event"]["connector"]["version"] = "ContentDigest".into();
        web["event"]["reviewed_at_source"] = "Unavailable".into();
        web
    };
    let error = reconstruct_event("MaterialUpstreamChanged", &web_marker)
        .expect_err("a web observation never carries a reviewed state");
    assert!(
        error.contains("an online material record is inconsistent"),
        "{error}"
    );
    // An unknown state name does not decode either.
    let mut unknown = metadata.clone();
    unknown["event"]["reviewed_at_source"] = "Elsewhere".into();
    assert!(reconstruct_event("MaterialUpstreamChanged", &unknown).is_err());
}

#[test]
fn git_material_and_scope_events_roundtrip_the_ledger_codec_with_the_three_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        connector_scope_stream_id, ConnectorIssue, ConnectorKind, ConnectorScopeEvent,
        ConnectorScopeGranted, ConnectorSource, ConnectorVersion, ContentDigest, ContentRef,
        GitObjectId, GitPin, GitReference, GitScope, GitSource, MaterialAudience,
        MaterialRegistered, MaterialRevised, OnlineFormat, SourceBoundary,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    let git_id = |digit: &str| GitObjectId::parse(&digit.repeat(40)).expect("a git object id");
    let source = |failed: bool| ConnectorSource {
        kind: ConnectorKind::Git,
        connection: "fake-git".into(),
        provider: reference(75),
        boundary: SourceBoundary::ConnectionInternal,
        collected_at_micros: 1_700_000_000_000_000,
        version: (!failed).then_some(ConnectorVersion::GitCommit),
        format: (!failed).then_some(OnlineFormat::Markdown),
        body_sha256: (!failed).then(|| ContentDigest::of(b"# Guide\n")),
        issue: failed.then_some(ConnectorIssue::NotAFile),
        revision: None,
        grant: Some(id(60)),
        git: Some(GitSource {
            reference: if failed {
                GitReference::Tag(reference(76))
            } else {
                GitReference::Branch(reference(76))
            },
            pin: (!failed).then(|| GitPin {
                commit: git_id("a"),
                blob: git_id("b"),
                committed_at_micros: 1_699_999_000_000_000,
            }),
        }),
        conversation: None,
    };
    // The fixtures of the static domain goldens.
    let registered = |failed: bool| MaterialRegistered {
        schema_version: 1,
        topic_id: id(1),
        material_id: id(70),
        title: reference(71),
        body: reference(72),
        original_location: Some(reference(73)),
        source_revision: (!failed).then(|| reference(74)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(2),
        attachment: None,
        offline: None,
        connector: Some(source(failed)),
    };
    let revised = MaterialRevised {
        schema_version: 1,
        material_id: id(70),
        topic_id: id(1),
        version: 2,
        body: reference(80),
        reason: reference(81),
        revised_by: id(2),
        attachment: None,
        connector: Some(ConnectorSource {
            revision: Some(reference(82)),
            collected_at_micros: 1_700_000_100_000_000,
            ..source(false)
        }),
    };
    let scope = GitScope::new("team/handbook", Some("/docs/")).expect("a valid Git scope");
    let granted = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
        ConnectorScopeGranted {
            topic_id: id(1),
            grant_id: id(2),
            connection: "fake-git".to_owned(),
            kind: ConnectorKind::Git,
            scope: reference(3),
            scope_sha256: scope.digest(),
            granted_by: id(4),
        },
    ));
    let cases = [
        (
            DomainEvent::MaterialRegistered(registered(false)),
            "MaterialRegistered",
            id(70),
            Some(include_str!(
                "../../domain/tests/golden/workbench_material_registered_git.canonical.hex"
            )),
        ),
        (
            DomainEvent::MaterialRegistered(registered(true)),
            "MaterialRegistered",
            id(70),
            Some(include_str!(
                "../../domain/tests/golden/workbench_material_registered_git_unconfirmed.canonical.hex"
            )),
        ),
        (
            DomainEvent::MaterialRevised(revised),
            "MaterialRevised",
            id(70),
            None,
        ),
        (
            granted,
            "ConnectorScope",
            connector_scope_stream_id(id(1)),
            Some(include_str!(
                "../../domain/tests/golden/connector_scope_granted_git.canonical.hex"
            )),
        ),
    ];
    for (domain, kind, stream, golden) in cases {
        let recorded = record_of(&domain, stream);
        if let Some(golden) = golden {
            assert_eq!(recorded.header.payload, golden_bytes(golden), "{kind}");
        }
        let wire = recorded_event_to_wire(&recorded).expect("translates");
        assert_eq!(wire.kind, kind);
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(kind, &metadata).expect("decodes");
        assert_eq!(rebuilt, domain, "{kind}");
        verify_reconstructed_event_payload(kind, &rebuilt, &recorded.header.payload)
            .expect("rebuilt event keeps its canonical bytes");
    }
    // The Git source rides inside the connector with exactly its keys.
    let wire = recorded_event_to_wire(&record_of(
        &DomainEvent::MaterialRegistered(registered(false)),
        id(70),
    ))
    .expect("translates");
    let git = wire.payload["connector"]["git"].as_object().expect("git");
    let mut keys: Vec<&str> = git.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["pin", "reference"]);
    let pin = git["pin"].as_object().expect("pin");
    let mut keys: Vec<&str> = pin.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["blob", "commit", "committed_at_micros"]);
    let unconfirmed = recorded_event_to_wire(&record_of(
        &DomainEvent::MaterialRegistered(registered(true)),
        id(70),
    ))
    .expect("translates");
    assert!(unconfirmed.payload["connector"]["git"].get("pin").is_none());

    // A stored Git source that breaks a rule is corrupt: it does not decode
    // and the error names no stored value.
    let metadata = serde_json::json!({ "event": wire.payload });
    macro_rules! rejects {
        ($name:expr, $p:ident => $edit:expr) => {{
            let mut $p = metadata.clone();
            $edit;
            let error = reconstruct_event("MaterialRegistered", &$p).expect_err($name);
            assert!(
                error.contains("an online material record is inconsistent")
                    || error.contains("a git object id is invalid"),
                "{}: {error}",
                $name
            );
            assert!(!error.contains(&"a".repeat(8)), "{}: {error}", $name);
        }};
    }
    rejects!("kind web", p => p["event"]["connector"]["kind"] = "Web".into());
    rejects!("no git", p => p["event"]["connector"]["git"] = serde_json::json!(null));
    rejects!("public boundary", p => p["event"]["connector"]["boundary"] = "PublicWeb".into());
    rejects!("etag version", p => p["event"]["connector"]["version"] = "ETag".into());
    rejects!("pin and issue", p => p["event"]["connector"]["issue"] = "NotAFile".into());
    rejects!("no pin", p => p["event"]["connector"]["git"]["pin"] = serde_json::json!(null));
    rejects!("short commit", p => p["event"]["connector"]["git"]["pin"]["commit"] = "abc1234".into());
    rejects!("uppercase blob", p => p["event"]["connector"]["git"]["pin"]["blob"] = "B".repeat(40).into());
    rejects!("zero commit time", p => p["event"]["connector"]["git"]["pin"]["committed_at_micros"] = 0.into());
}

#[test]
fn slack_material_and_scope_events_roundtrip_the_ledger_codec_with_the_four_golden_bytes() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::{
        connector_scope_stream_id, ChannelScope, ConnectorIssue, ConnectorKind,
        ConnectorScopeEvent, ConnectorScopeGranted, ConnectorSource, ConnectorVersion,
        ContentDigest, ContentRef, ConversationSource, ConversationUnit, MaterialAudience,
        MaterialRegistered, MaterialRevised, OnlineFormat, SourceBoundary,
    };
    let id = Uuid::from_u128;
    let reference = |n: u128| ContentRef {
        content_id: id(n),
        version: 1,
    };
    let source =
        |unit: ConversationUnit, boundary: SourceBoundary, issue: Option<ConnectorIssue>| {
            let read = issue.is_none();
            ConnectorSource {
                kind: ConnectorKind::Slack,
                connection: "fake-slack".into(),
                provider: reference(85),
                boundary,
                collected_at_micros: 1_700_000_000_000_000,
                version: read.then_some(ConnectorVersion::ContentDigest),
                format: read.then_some(OnlineFormat::Conversation),
                body_sha256: read.then(|| ContentDigest::of(b"Slack conversation in #design")),
                issue,
                revision: None,
                grant: Some(id(60)),
                git: None,
                conversation: Some(ConversationSource {
                    unit,
                    scope: reference(86),
                    label: reference(87),
                    messages: if read { 4 } else { 0 },
                    speakers: if read { 3 } else { 0 },
                }),
            }
        };
    // The fixtures of the static domain goldens.
    let registered = |connector: ConnectorSource| MaterialRegistered {
        schema_version: 1,
        topic_id: id(1),
        material_id: id(80),
        title: reference(81),
        body: reference(82),
        original_location: Some(reference(83)),
        source_revision: connector.issue.is_none().then(|| reference(84)),
        authored_at_micros: None,
        audience: MaterialAudience::Registrant,
        registered_by: id(2),
        attachment: None,
        offline: None,
        connector: Some(connector),
    };
    let thread = source(
        ConversationUnit::Thread,
        SourceBoundary::PrivateChannel,
        None,
    );
    let window = source(
        ConversationUnit::Window,
        SourceBoundary::PublicChannel,
        None,
    );
    let unconfirmed = source(
        ConversationUnit::Thread,
        SourceBoundary::PrivateChannel,
        Some(ConnectorIssue::ProviderError),
    );
    let revised = MaterialRevised {
        schema_version: 1,
        material_id: id(80),
        topic_id: id(1),
        version: 2,
        body: reference(90),
        reason: reference(91),
        revised_by: id(2),
        attachment: None,
        connector: Some(ConnectorSource {
            revision: Some(reference(92)),
            collected_at_micros: 1_700_000_100_000_000,
            boundary: SourceBoundary::PublicChannel,
            ..thread.clone()
        }),
    };
    let channel = ChannelScope::new("C0ABCDEFGH").expect("a valid channel scope");
    let granted = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeGranted(
        ConnectorScopeGranted {
            topic_id: id(1),
            grant_id: id(2),
            connection: "fake-slack".to_owned(),
            kind: ConnectorKind::Slack,
            scope: reference(3),
            scope_sha256: channel.digest(),
            granted_by: id(4),
        },
    ));
    let cases = [
        (
            DomainEvent::MaterialRegistered(registered(thread.clone())),
            "MaterialRegistered",
            id(80),
            Some(include_str!(
                "../../domain/tests/golden/workbench_material_registered_slack_thread.canonical.hex"
            )),
        ),
        (
            DomainEvent::MaterialRegistered(registered(window)),
            "MaterialRegistered",
            id(80),
            Some(include_str!(
                "../../domain/tests/golden/workbench_material_registered_slack_window.canonical.hex"
            )),
        ),
        (
            DomainEvent::MaterialRegistered(registered(unconfirmed)),
            "MaterialRegistered",
            id(80),
            Some(include_str!(
                "../../domain/tests/golden/workbench_material_registered_slack_unconfirmed.canonical.hex"
            )),
        ),
        (
            DomainEvent::MaterialRevised(revised),
            "MaterialRevised",
            id(80),
            None,
        ),
        (
            granted,
            "ConnectorScope",
            connector_scope_stream_id(id(1)),
            Some(include_str!(
                "../../domain/tests/golden/connector_scope_granted_slack_channel.canonical.hex"
            )),
        ),
    ];
    for (domain, kind, stream, golden) in cases {
        let recorded = record_of(&domain, stream);
        if let Some(golden) = golden {
            assert_eq!(recorded.header.payload, golden_bytes(golden), "{kind}");
        }
        let wire = recorded_event_to_wire(&recorded).expect("translates");
        assert_eq!(wire.kind, kind);
        let metadata = serde_json::json!({ "event": wire.payload });
        let rebuilt = reconstruct_event(kind, &metadata).expect("decodes");
        assert_eq!(rebuilt, domain, "{kind}");
        verify_reconstructed_event_payload(kind, &rebuilt, &recorded.header.payload)
            .expect("rebuilt event keeps its canonical bytes");
    }
    // The conversation rides inside the connector with exactly its keys, and
    // an unconfirmed registration keeps its scope with zero counts.
    let wire = recorded_event_to_wire(&record_of(
        &DomainEvent::MaterialRegistered(registered(thread.clone())),
        id(80),
    ))
    .expect("translates");
    let conversation = wire.payload["connector"]["conversation"]
        .as_object()
        .expect("conversation");
    let mut keys: Vec<&str> = conversation.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(keys, ["label", "messages", "scope", "speakers", "unit"]);
    assert_eq!(wire.payload["connector"]["kind"], "Slack");
    assert_eq!(wire.payload["connector"]["boundary"], "PrivateChannel");
    assert_eq!(wire.payload["connector"]["format"], "Conversation");
    let unread = recorded_event_to_wire(&record_of(
        &DomainEvent::MaterialRegistered(registered(source(
            ConversationUnit::Thread,
            SourceBoundary::PrivateChannel,
            Some(ConnectorIssue::ProviderError),
        ))),
        id(80),
    ))
    .expect("translates");
    assert_eq!(unread.payload["connector"]["conversation"]["messages"], 0);
    assert_eq!(unread.payload["connector"]["conversation"]["speakers"], 0);

    // A stored Slack source that breaks a rule is corrupt: it does not decode
    // and the error names no stored value.
    let read_metadata = serde_json::json!({ "event": wire.payload });
    let unread_metadata = serde_json::json!({ "event": unread.payload });
    macro_rules! rejects {
        ($base:expr, $name:expr, $p:ident => $edit:expr) => {{
            let mut $p = $base.clone();
            $edit;
            let error = reconstruct_event("MaterialRegistered", &$p).expect_err($name);
            assert!(
                error.contains("an online material record is inconsistent"),
                "{}: {error}",
                $name
            );
            assert!(!error.contains("fake-slack"), "{}: {error}", $name);
        }};
    }
    // The two bases decode as they are.
    reconstruct_event("MaterialRegistered", &read_metadata).expect("read source decodes");
    reconstruct_event("MaterialRegistered", &unread_metadata).expect("unread source decodes");
    rejects!(read_metadata, "kind web", p => p["event"]["connector"]["kind"] = "Web".into());
    rejects!(read_metadata, "no conversation", p => p["event"]["connector"]["conversation"] = serde_json::json!(null));
    rejects!(read_metadata, "web boundary", p => p["event"]["connector"]["boundary"] = "PublicWeb".into());
    rejects!(read_metadata, "etag version", p => p["event"]["connector"]["version"] = "ETag".into());
    rejects!(read_metadata, "markdown format", p => p["event"]["connector"]["format"] = "Markdown".into());
    rejects!(read_metadata, "no messages", p => p["event"]["connector"]["conversation"]["messages"] = 0.into());
    rejects!(read_metadata, "more speakers than messages", p => p["event"]["connector"]["conversation"]["speakers"] = 9.into());
    rejects!(unread_metadata, "unread on a public channel", p => p["event"]["connector"]["boundary"] = "PublicChannel".into());
    rejects!(unread_metadata, "unread with messages", p => p["event"]["connector"]["conversation"]["messages"] = 1.into());
    rejects!(unread_metadata, "direct conversation", p => p["event"]["connector"]["issue"] = "DirectConversation".into());
}

#[test]
fn a_deletion_request_roundtrips_the_ledger_codec_as_identifiers_only() {
    use ideapot_adapters::ledger_codec::{reconstruct_event, verify_reconstructed_event_payload};
    use ideapot_application::MaterialDeletionRequested;
    let id = Uuid::from_u128;
    let domain = DomainEvent::MaterialDeletionRequested(MaterialDeletionRequested {
        schema_version: 1,
        topic_id: id(1),
        material_id: id(9),
        material_version: 3,
        requested_by: id(2),
    });
    let recorded = record_of(&domain, id(9));
    let wire = recorded_event_to_wire(&recorded).expect("translates");
    assert_eq!(wire.kind, "MaterialDeletionRequested");
    let fields = wire.payload.as_object().expect("event fields");
    let mut keys: Vec<&str> = fields.keys().map(String::as_str).collect();
    keys.sort_unstable();
    assert_eq!(
        keys,
        [
            "material_id",
            "material_version",
            "requested_by",
            "schema_version",
            "topic_id"
        ]
    );
    let metadata = serde_json::json!({ "event": wire.payload });
    let rebuilt = reconstruct_event("MaterialDeletionRequested", &metadata).expect("decodes");
    assert_eq!(rebuilt, domain);
    verify_reconstructed_event_payload(
        "MaterialDeletionRequested",
        &rebuilt,
        &recorded.header.payload,
    )
    .expect("rebuilt event keeps its canonical bytes");

    let mut corrupt = metadata.clone();
    corrupt["event"]["material_id"] = 7.into();
    assert!(reconstruct_event("MaterialDeletionRequested", &corrupt).is_err());
}
