// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;

pub(super) fn pose_digest(topic_id: Uuid, question: &str) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-question-v1");
    hasher.update(topic_id.as_bytes());
    length_prefixed(&mut hasher, question);
    hasher.finalize().into()
}

/// An unmarked answer keeps the `client-answer-v1` bytes; a marked one is
/// `client-answer-v2` with the same fields followed by the marks in request
/// order (count, then each mark's kind, id for a claim or an invariant, and
/// version).
pub(super) fn record_digest(
    request: &RecordClientAnswerRequest,
    quote: &str,
    speaker: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(if request.changes.is_empty() {
        b"client-answer-v1"
    } else {
        b"client-answer-v2"
    });
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.question.to_be_bytes());
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    digest_marks(&mut hasher, &request.changes);
    hasher.finalize().into()
}

pub(super) fn opinion_digest(
    request: &RecordClientOpinionRequest,
    quote: &str,
    speaker: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(if request.changes.is_empty() {
        b"client-opinion-v1"
    } else {
        b"client-opinion-v2"
    });
    hasher.update(request.topic_id.as_bytes());
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    digest_marks(&mut hasher, &request.changes);
    hasher.finalize().into()
}

fn digest_marks(hasher: &mut Sha256, marks: &[ClientContextMark]) {
    if !marks.is_empty() {
        digest_mark_list(hasher, marks);
    }
}

/// The marks' count, then each mark's kind, id for a claim or an invariant,
/// and version, in request order.
fn digest_mark_list(hasher: &mut Sha256, marks: &[ClientContextMark]) {
    hasher.update((marks.len() as u64).to_be_bytes());
    for mark in marks {
        match *mark {
            ClientContextMark::Claim { id, version } => {
                hasher.update([0u8]);
                hasher.update(id.as_bytes());
                hasher.update(version.to_be_bytes());
            }
            ClientContextMark::Invariant { id, version } => {
                hasher.update([1u8]);
                hasher.update(id.as_bytes());
                hasher.update(version.to_be_bytes());
            }
            ClientContextMark::Decision { version } => {
                hasher.update([2u8]);
                hasher.update(version.to_be_bytes());
            }
        }
    }
}

/// `client-correction-v1`: the topic, the statement number, the wording
/// version seen, the trimmed words and speaker, the channel, the said date and
/// the trimmed reason.
pub(super) fn correct_digest(
    request: &CorrectClientStatementRequest,
    quote: &str,
    speaker: &str,
    reason: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-correction-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.statement.to_be_bytes());
    hasher.update(request.version.to_be_bytes());
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    length_prefixed(&mut hasher, reason);
    hasher.finalize().into()
}

/// `client-supersede-v1`: the topic, the superseded number, the trimmed words
/// and speaker, the channel, the said date, then the marks with their count
/// always present (0 when nothing is marked).
pub(super) fn supersede_digest(
    request: &SupersedeClientStatementRequest,
    quote: &str,
    speaker: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-supersede-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.supersedes.to_be_bytes());
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    digest_mark_list(&mut hasher, &request.changes);
    hasher.finalize().into()
}

/// `client-question-relayed-v1`: the topic, the question number, the
/// channel code and the relayed date.
pub(super) fn relay_digest(request: &RecordClientQuestionRelayedRequest) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-question-relayed-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.question.to_be_bytes());
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.relayed_on_micros.to_be_bytes());
    hasher.finalize().into()
}

/// `client-no-response-v1`: the topic, the question number, the relay
/// number, the checked date and the trimmed reason.
pub(super) fn no_response_digest(
    request: &RecordClientNoResponseRequest,
    reason: &str,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-no-response-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.question.to_be_bytes());
    hasher.update(request.relay.to_be_bytes());
    hasher.update(request.checked_on_micros.to_be_bytes());
    length_prefixed(&mut hasher, reason);
    hasher.finalize().into()
}

/// `client-result-relay-v1`: the topic, the previewed official version, the
/// previewed standing (0 current; 1, the reconsideration and the topic
/// version it opened at; 2 and the agreed topic version), the channel code
/// and the relayed date.
pub(super) fn result_relay_digest(request: &RecordResultReviewRelayRequest) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-result-relay-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.official_version.to_be_bytes());
    match request.standing {
        RelayedOfficialStanding::Current => hasher.update([0u8]),
        RelayedOfficialStanding::UnderReconsideration {
            reconsideration,
            since_topic_version,
        } => {
            hasher.update([1u8]);
            hasher.update(reconsideration.to_be_bytes());
            hasher.update(since_topic_version.to_be_bytes());
        }
        RelayedOfficialStanding::NotCurrent {
            agreed_topic_version,
        } => {
            hasher.update([2u8]);
            hasher.update(agreed_topic_version.to_be_bytes());
        }
    }
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.relayed_on_micros.to_be_bytes());
    hasher.finalize().into()
}

/// `client-review-v1`: the topic, the result relay, the outcome code, the
/// checked conditions (0, or 1 and the text), the checked words and
/// speaker, the channel code, the said date, the evidence (0, or 1, the
/// material id and version), the replacement (0; 1 and the later response's
/// replaced number; 2, the corrected number and the checked reason), then the
/// marks with their count always present.
pub(super) fn review_digest(
    request: &RecordClientReviewRequest,
    outcome: CheckedOutcome<'_>,
    quote: &str,
    speaker: &str,
    replaces: Option<CheckedReplaces<'_>>,
) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(b"client-review-v1");
    hasher.update(request.topic_id.as_bytes());
    hasher.update(request.result_relay.to_be_bytes());
    hasher.update([outcome.code()]);
    match outcome {
        CheckedOutcome::ConditionallyAccepted(conditions) => {
            hasher.update([1u8]);
            length_prefixed(&mut hasher, conditions);
        }
        CheckedOutcome::Accepted
        | CheckedOutcome::NotAccepted
        | CheckedOutcome::ChangeRequested => {
            hasher.update([0u8]);
        }
    }
    length_prefixed(&mut hasher, quote);
    length_prefixed(&mut hasher, speaker);
    hasher.update([channel_code(request.channel)]);
    hasher.update(request.source_time_micros.to_be_bytes());
    match &request.evidence {
        Some(evidence) => {
            hasher.update([1u8]);
            hasher.update(evidence.material_id.as_bytes());
            hasher.update(evidence.version.to_be_bytes());
        }
        None => hasher.update([0u8]),
    }
    match replaces {
        None => hasher.update([0u8]),
        Some(CheckedReplaces::LaterResponse(review)) => {
            hasher.update([1u8]);
            hasher.update(review.to_be_bytes());
        }
        Some(CheckedReplaces::Correction(review, reason)) => {
            hasher.update([2u8]);
            hasher.update(review.to_be_bytes());
            length_prefixed(&mut hasher, reason);
        }
    }
    digest_mark_list(&mut hasher, &request.changes);
    hasher.finalize().into()
}
