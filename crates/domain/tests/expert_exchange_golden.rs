// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use ideapot_domain::{expert_exchange::ExpertExchangeEvent, topic::ContentRef};
use ideapot_kernel::{
    canonical::{CanonicalEncode, CanonicalEncoder},
    Uuid,
};

fn encode_hex(event: &impl CanonicalEncode) -> String {
    let mut encoder = CanonicalEncoder::new();
    event.encode(&mut encoder);
    encoder
        .finish()
        .as_bytes()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect()
}

fn content(id: u128) -> ContentRef {
    ContentRef {
        content_id: Uuid::from_u128(id),
        version: 1,
    }
}

#[test]
fn every_expert_exchange_event_replays_a_static_canonical_golden() {
    let request = Uuid::from_u128(21);
    let topic = Uuid::from_u128(2);
    let requester = Uuid::from_u128(3);
    let responder = Uuid::from_u128(22);
    let cases = [
        (
            "expert_answer_recorded",
            encode_hex(&ExpertExchangeEvent::ExpertAnswerRecorded {
                request_id: request,
                topic_id: topic,
                requester_id: requester,
                responder_id: responder,
                answer: content(7),
                context_topic_version: 9,
            }),
            include_str!("golden/expert_answer_recorded.canonical.hex"),
        ),
        (
            "expert_request_declined",
            encode_hex(&ExpertExchangeEvent::ExpertRequestDeclined {
                request_id: request,
                topic_id: topic,
                requester_id: requester,
                responder_id: responder,
                note: Some(content(8)),
                context_topic_version: 9,
            }),
            include_str!("golden/expert_request_declined.canonical.hex"),
        ),
        (
            "expert_answer_withdrawn",
            encode_hex(&ExpertExchangeEvent::ExpertAnswerWithdrawn {
                request_id: request,
                topic_id: topic,
                requester_id: requester,
                responder_id: responder,
            }),
            include_str!("golden/expert_answer_withdrawn.canonical.hex"),
        ),
        (
            "expert_request_withdrawn",
            encode_hex(&ExpertExchangeEvent::ExpertRequestWithdrawn {
                request_id: request,
                topic_id: topic,
                requester_id: requester,
                recipient_id: responder,
            }),
            include_str!("golden/expert_request_withdrawn.canonical.hex"),
        ),
    ];
    for (name, actual, expected) in cases {
        assert_eq!(
            actual,
            expected.trim(),
            "canonical golden mismatch for {name}.canonical.hex"
        );
    }
}

#[test]
fn declined_without_a_note_encodes_differently_from_one_with_a_note() {
    let base = |note| ExpertExchangeEvent::ExpertRequestDeclined {
        request_id: Uuid::from_u128(21),
        topic_id: Uuid::from_u128(2),
        requester_id: Uuid::from_u128(3),
        responder_id: Uuid::from_u128(22),
        note,
        context_topic_version: 9,
    };
    assert_ne!(encode_hex(&base(None)), encode_hex(&base(Some(content(8)))));
}
