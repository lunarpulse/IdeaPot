// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use std::collections::BTreeSet;

use ideapot_domain::{
    access::{expert_response_visible, TopicAccessFacts},
    expert_exchange::{
        self, AnswerExpertRequest, DeclineExpertRequest, ExchangeRequestFacts, ExpertExchangeError,
        ExpertExchangeEvent, ExpertExchangeState, ExpertExchangeStatus, WithdrawExpertAnswer,
        WithdrawExpertRequest,
    },
    topic::ContentRef,
};
use ideapot_kernel::Uuid;

const REQUEST: u128 = 50;
const TOPIC: u128 = 2;
const REQUESTER: u128 = 3;
const EXPERT: u128 = 4;
const OTHER: u128 = 5;

fn id(value: u128) -> Uuid {
    Uuid::from_u128(value)
}

fn content(value: u128) -> ContentRef {
    ContentRef {
        content_id: id(value),
        version: 1,
    }
}

fn facts(members: &[u128], related: &[u128]) -> TopicAccessFacts {
    TopicAccessFacts {
        topic_id: id(TOPIC),
        members: members.iter().copied().map(id).collect::<BTreeSet<_>>(),
        related: related.iter().copied().map(id).collect::<BTreeSet<_>>(),
        version: 7,
    }
}

fn current() -> TopicAccessFacts {
    facts(&[REQUESTER, EXPERT, OTHER], &[EXPERT])
}

fn request(dispatched: bool) -> ExchangeRequestFacts {
    ExchangeRequestFacts {
        request_id: id(REQUEST),
        topic_id: id(TOPIC),
        requester_id: id(REQUESTER),
        recipient_id: id(EXPERT),
        dispatched,
    }
}

fn answer(responder: u128) -> AnswerExpertRequest {
    AnswerExpertRequest {
        request_id: id(REQUEST),
        responder_id: id(responder),
        answer: content(60),
    }
}

fn decline(responder: u128, note: Option<ContentRef>) -> DeclineExpertRequest {
    DeclineExpertRequest {
        request_id: id(REQUEST),
        responder_id: id(responder),
        note,
    }
}

fn withdraw_answer(responder: u128) -> WithdrawExpertAnswer {
    WithdrawExpertAnswer {
        request_id: id(REQUEST),
        responder_id: id(responder),
    }
}

fn withdraw_request(requester: u128) -> WithdrawExpertRequest {
    WithdrawExpertRequest {
        request_id: id(REQUEST),
        requester_id: id(requester),
    }
}

fn state(status: ExpertExchangeStatus) -> ExpertExchangeState {
    ExpertExchangeState {
        status,
        responder_id: (status != ExpertExchangeStatus::Open
            && status != ExpertExchangeStatus::RequestWithdrawn)
            .then(|| id(EXPERT)),
    }
}

fn open() -> ExpertExchangeState {
    ExpertExchangeState::default()
}

#[test]
fn a_new_exchange_is_open() {
    assert_eq!(open().status, ExpertExchangeStatus::Open);
    assert_eq!(open().responder_id, None);
}

#[test]
fn the_recipient_answers_a_dispatched_open_request() {
    let events =
        expert_exchange::decide_answer(&open(), &current(), &request(true), answer(EXPERT))
            .unwrap_or_default();
    assert_eq!(
        events,
        vec![ExpertExchangeEvent::ExpertAnswerRecorded {
            request_id: id(REQUEST),
            topic_id: id(TOPIC),
            requester_id: id(REQUESTER),
            responder_id: id(EXPERT),
            answer: content(60),
            context_topic_version: 7,
        }]
    );
}

#[test]
fn answer_and_decline_reject_everyone_but_a_current_related_recipient() {
    let cases: Vec<(&str, TopicAccessFacts, ExchangeRequestFacts, u128)> = vec![
        ("not dispatched", current(), request(false), EXPERT),
        ("requester", current(), request(true), REQUESTER),
        ("third party", current(), request(true), OTHER),
        (
            "recipient no longer related",
            facts(&[REQUESTER, EXPERT, OTHER], &[]),
            request(true),
            EXPERT,
        ),
        (
            "recipient removed",
            facts(&[REQUESTER, OTHER], &[]),
            request(true),
            EXPERT,
        ),
        (
            "requester removed",
            facts(&[EXPERT, OTHER], &[EXPERT]),
            request(true),
            EXPERT,
        ),
    ];
    for (name, topic, request, responder) in cases {
        assert_eq!(
            expert_exchange::decide_answer(&open(), &topic, &request, answer(responder)),
            Err(ExpertExchangeError::NotVisible),
            "answer: {name}"
        );
        assert_eq!(
            expert_exchange::decide_decline(&open(), &topic, &request, decline(responder, None)),
            Err(ExpertExchangeError::NotVisible),
            "decline: {name}"
        );
    }
    let mut wrong_request = answer(EXPERT);
    wrong_request.request_id = id(999);
    assert_eq!(
        expert_exchange::decide_answer(&open(), &current(), &request(true), wrong_request),
        Err(ExpertExchangeError::NotVisible)
    );
}

#[test]
fn only_an_open_exchange_takes_an_answer_or_a_decline() {
    for status in [
        ExpertExchangeStatus::Answered,
        ExpertExchangeStatus::Declined,
        ExpertExchangeStatus::AnswerWithdrawn,
        ExpertExchangeStatus::RequestWithdrawn,
    ] {
        assert_eq!(
            expert_exchange::decide_answer(
                &state(status),
                &current(),
                &request(true),
                answer(EXPERT)
            ),
            Err(ExpertExchangeError::NotOpen),
            "{status:?}"
        );
        assert_eq!(
            expert_exchange::decide_decline(
                &state(status),
                &current(),
                &request(true),
                decline(EXPERT, None)
            ),
            Err(ExpertExchangeError::NotOpen),
            "{status:?}"
        );
    }
}

#[test]
fn decline_keeps_an_optional_note() {
    for note in [None, Some(content(61))] {
        let events = expert_exchange::decide_decline(
            &open(),
            &current(),
            &request(true),
            decline(EXPERT, note.clone()),
        )
        .unwrap_or_default();
        assert_eq!(
            events,
            vec![ExpertExchangeEvent::ExpertRequestDeclined {
                request_id: id(REQUEST),
                topic_id: id(TOPIC),
                requester_id: id(REQUESTER),
                responder_id: id(EXPERT),
                note,
                context_topic_version: 7,
            }]
        );
    }
}

#[test]
fn the_responder_withdraws_their_answer_even_after_losing_relatedness() {
    for topic in [current(), facts(&[REQUESTER, EXPERT, OTHER], &[])] {
        let events = expert_exchange::decide_withdraw_answer(
            &state(ExpertExchangeStatus::Answered),
            &topic,
            &request(true),
            withdraw_answer(EXPERT),
        )
        .unwrap_or_default();
        assert_eq!(
            events,
            vec![ExpertExchangeEvent::ExpertAnswerWithdrawn {
                request_id: id(REQUEST),
                topic_id: id(TOPIC),
                requester_id: id(REQUESTER),
                responder_id: id(EXPERT),
            }]
        );
    }
}

#[test]
fn answer_withdrawal_needs_a_member_responder_and_an_answer() {
    let answered = state(ExpertExchangeStatus::Answered);
    for (responder, topic) in [
        (EXPERT, facts(&[REQUESTER, OTHER], &[])),
        (REQUESTER, current()),
        (OTHER, current()),
    ] {
        assert_eq!(
            expert_exchange::decide_withdraw_answer(
                &answered,
                &topic,
                &request(true),
                withdraw_answer(responder)
            ),
            Err(ExpertExchangeError::NotVisible)
        );
    }
    assert_eq!(
        expert_exchange::decide_withdraw_answer(
            &answered,
            &current(),
            &request(false),
            withdraw_answer(EXPERT)
        ),
        Err(ExpertExchangeError::NotVisible)
    );
    for status in [
        ExpertExchangeStatus::Open,
        ExpertExchangeStatus::Declined,
        ExpertExchangeStatus::AnswerWithdrawn,
        ExpertExchangeStatus::RequestWithdrawn,
    ] {
        assert_eq!(
            expert_exchange::decide_withdraw_answer(
                &state(status),
                &current(),
                &request(true),
                withdraw_answer(EXPERT)
            ),
            Err(ExpertExchangeError::NotAnswered),
            "{status:?}"
        );
    }
}

#[test]
fn the_requester_withdraws_only_an_open_sent_request() {
    let events = expert_exchange::decide_withdraw_request(
        &open(),
        &current(),
        &request(true),
        withdraw_request(REQUESTER),
    )
    .unwrap_or_default();
    assert_eq!(
        events,
        vec![ExpertExchangeEvent::ExpertRequestWithdrawn {
            request_id: id(REQUEST),
            topic_id: id(TOPIC),
            requester_id: id(REQUESTER),
            recipient_id: id(EXPERT),
        }]
    );
    for status in [
        ExpertExchangeStatus::Answered,
        ExpertExchangeStatus::Declined,
        ExpertExchangeStatus::AnswerWithdrawn,
        ExpertExchangeStatus::RequestWithdrawn,
    ] {
        assert_eq!(
            expert_exchange::decide_withdraw_request(
                &state(status),
                &current(),
                &request(true),
                withdraw_request(REQUESTER)
            ),
            Err(ExpertExchangeError::NotOpen),
            "{status:?}"
        );
    }
    for (name, topic, request, requester) in [
        ("not dispatched", current(), request(false), REQUESTER),
        ("not the owner", current(), request(true), EXPERT),
        ("third party", current(), request(true), OTHER),
        (
            "requester removed",
            facts(&[EXPERT, OTHER], &[EXPERT]),
            request(true),
            REQUESTER,
        ),
    ] {
        assert_eq!(
            expert_exchange::decide_withdraw_request(
                &open(),
                &topic,
                &request,
                withdraw_request(requester)
            ),
            Err(ExpertExchangeError::NotVisible),
            "{name}"
        );
    }
}

#[test]
fn evolve_moves_through_the_lifecycle_and_ends_in_terminal_states() {
    let recorded = |responder: u128| ExpertExchangeEvent::ExpertAnswerRecorded {
        request_id: id(REQUEST),
        topic_id: id(TOPIC),
        requester_id: id(REQUESTER),
        responder_id: id(responder),
        answer: content(60),
        context_topic_version: 7,
    };
    let declined = ExpertExchangeEvent::ExpertRequestDeclined {
        request_id: id(REQUEST),
        topic_id: id(TOPIC),
        requester_id: id(REQUESTER),
        responder_id: id(EXPERT),
        note: None,
        context_topic_version: 7,
    };
    let answer_withdrawn = ExpertExchangeEvent::ExpertAnswerWithdrawn {
        request_id: id(REQUEST),
        topic_id: id(TOPIC),
        requester_id: id(REQUESTER),
        responder_id: id(EXPERT),
    };
    let request_withdrawn = ExpertExchangeEvent::ExpertRequestWithdrawn {
        request_id: id(REQUEST),
        topic_id: id(TOPIC),
        requester_id: id(REQUESTER),
        recipient_id: id(EXPERT),
    };

    let mut folded = open();
    assert_eq!(
        expert_exchange::evolve(&mut folded, &recorded(EXPERT)),
        Ok(())
    );
    assert_eq!(folded.status, ExpertExchangeStatus::Answered);
    assert_eq!(folded.responder_id, Some(id(EXPERT)));
    assert_eq!(
        expert_exchange::evolve(&mut folded, &recorded(EXPERT)),
        Err(ExpertExchangeError::NotOpen)
    );
    assert_eq!(
        expert_exchange::evolve(&mut folded, &declined),
        Err(ExpertExchangeError::NotOpen)
    );
    assert_eq!(
        expert_exchange::evolve(&mut folded, &request_withdrawn),
        Err(ExpertExchangeError::NotOpen)
    );
    assert_eq!(
        expert_exchange::evolve(&mut folded, &answer_withdrawn),
        Ok(())
    );
    assert_eq!(folded.status, ExpertExchangeStatus::AnswerWithdrawn);
    assert_eq!(
        expert_exchange::evolve(&mut folded, &answer_withdrawn),
        Err(ExpertExchangeError::NotAnswered)
    );

    let mut declined_state = open();
    assert_eq!(
        expert_exchange::evolve(&mut declined_state, &declined),
        Ok(())
    );
    assert_eq!(declined_state.status, ExpertExchangeStatus::Declined);
    assert_eq!(
        expert_exchange::evolve(&mut declined_state, &answer_withdrawn),
        Err(ExpertExchangeError::NotAnswered)
    );

    let mut withdrawn = open();
    assert_eq!(
        expert_exchange::evolve(&mut withdrawn, &request_withdrawn),
        Ok(())
    );
    assert_eq!(withdrawn.status, ExpertExchangeStatus::RequestWithdrawn);
    assert_eq!(
        expert_exchange::evolve(&mut withdrawn, &recorded(EXPERT)),
        Err(ExpertExchangeError::NotOpen)
    );

    // A withdrawal by someone other than the recorded responder is out of order.
    let mut answered = open();
    assert_eq!(
        expert_exchange::evolve(&mut answered, &recorded(OTHER)),
        Ok(())
    );
    assert_eq!(
        expert_exchange::evolve(&mut answered, &answer_withdrawn),
        Err(ExpertExchangeError::NotAnswered)
    );
}

#[test]
fn a_response_stays_visible_to_the_requester_while_the_responder_is_a_member() {
    let (requester, responder, other) = (id(REQUESTER), id(EXPERT), id(OTHER));
    let topic = current();
    assert!(expert_response_visible(
        requester, &topic, requester, responder
    ));
    assert!(expert_response_visible(
        responder, &topic, requester, responder
    ));
    assert!(!expert_response_visible(
        other, &topic, requester, responder
    ));
    // Losing relatedness does not hide an answer that was already given.
    let unrelated = facts(&[REQUESTER, EXPERT, OTHER], &[]);
    assert!(expert_response_visible(
        requester, &unrelated, requester, responder
    ));
    // The responder is removed: the requester no longer sees the answer.
    let removed = facts(&[REQUESTER, OTHER], &[]);
    assert!(!expert_response_visible(
        requester, &removed, requester, responder
    ));
    assert!(!expert_response_visible(
        responder, &removed, requester, responder
    ));
    // The requester is removed: neither side reads the response through them.
    let requester_gone = facts(&[EXPERT, OTHER], &[EXPERT]);
    assert!(!expert_response_visible(
        requester,
        &requester_gone,
        requester,
        responder
    ));
    assert!(expert_response_visible(
        responder,
        &requester_gone,
        requester,
        responder
    ));
}
