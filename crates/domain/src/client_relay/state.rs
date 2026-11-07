// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use super::decide::ClientRelayError;
use super::events::*;
use crate::topic::ContentRef;
use ideapot_kernel::Uuid;

/// One kept question with its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuestionRecord {
    pub event_id: Uuid,
    pub posed: ClientQuestionPosed,
}

/// One wording of a client statement: the client's words, who said it, how
/// and on which UTC date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClientWording {
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
}

/// One correction of a statement with its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectionRecord {
    pub event_id: Uuid,
    pub corrected: ClientStatementCorrected,
}

/// One recorded client statement with its header event id, its current
/// wording and what later happened to it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatementRecord {
    pub event_id: Uuid,
    /// The recording event as recorded: wording version 1.
    pub recorded: ClientStatementRecorded,
    /// The current wording version, the version a claim citation names: 1
    /// when recorded, plus 1 per correction.
    pub version: u64,
    /// The wording at `version`.
    pub current: ClientWording,
    /// In wording-version order.
    pub corrections: Vec<CorrectionRecord>,
    /// The number of the statement that superseded this one.
    pub superseded_by: Option<u64>,
}

/// One recorded relay of a question with its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RelayRecord {
    pub event_id: Uuid,
    pub relayed: ClientQuestionRelayed,
}

/// One recorded no response with its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NoResponseRecord {
    pub event_id: Uuid,
    pub recorded: ClientNoResponseRecorded,
}

/// One recorded result relay with its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResultRelayRecord {
    pub event_id: Uuid,
    pub relayed: ResultReviewRelayed,
}

/// One recorded client review response with its header event id.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ReviewRecord {
    pub event_id: Uuid,
    pub recorded: ClientReviewRecorded,
}

/// Where a kept question stands, from the relay records alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientQuestionStatus {
    /// No client answer and no relay recorded.
    Kept,
    /// No client answer; the latest relay has no recorded no response.
    Relayed,
    /// No client answer; the latest relay has a recorded no response.
    NoResponseRecorded,
    /// At least one client answer to the question is recorded.
    AnswerRecorded,
}

impl ClientQuestionStatus {
    /// Whether no client answer to the question is recorded. Relaying it, a
    /// recorded no response, time passing, team agreement and
    /// officialization never confirm a question.
    pub fn client_unconfirmed(self) -> bool {
        !matches!(self, Self::AnswerRecorded)
    }
}

/// Every client relay record of one topic, folded from its relay stream.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientRelayState {
    /// The relay-stream version (its event count).
    pub version: u64,
    /// In question-number order.
    pub questions: Vec<QuestionRecord>,
    /// In statement-number order.
    pub statements: Vec<StatementRecord>,
    /// In relay-number order.
    pub relays: Vec<RelayRecord>,
    /// In no-response-number order.
    pub no_responses: Vec<NoResponseRecord>,
    /// In result-relay-number order.
    pub result_relays: Vec<ResultRelayRecord>,
    /// In review-number order.
    pub reviews: Vec<ReviewRecord>,
}

impl ClientRelayState {
    pub fn question(&self, question: u64) -> Option<&QuestionRecord> {
        let index = usize::try_from(question.checked_sub(1)?).ok()?;
        self.questions.get(index)
    }

    /// The answers recorded to the question, in statement-number order.
    /// Opinions are never answers.
    pub fn answers_to(&self, question: u64) -> impl Iterator<Item = &StatementRecord> {
        self.statements
            .iter()
            .filter(move |record| record.recorded.kind == ClientStatementKind::Answer { question })
    }

    /// The client opinions, in statement-number order.
    pub fn opinions(&self) -> impl Iterator<Item = &StatementRecord> {
        self.statements
            .iter()
            .filter(|record| record.recorded.kind == ClientStatementKind::Opinion)
    }

    /// The statement with this number, answer or opinion.
    pub fn statement(&self, statement: u64) -> Option<&StatementRecord> {
        let index = usize::try_from(statement.checked_sub(1)?).ok()?;
        self.statements.get(index)
    }

    /// The statement with this entity id, answer or opinion.
    pub fn statement_by_id(&self, statement_id: Uuid) -> Option<&StatementRecord> {
        self.statements
            .iter()
            .find(|record| record.recorded.statement_id == statement_id)
    }

    /// The relays of the question, in relay-number order.
    pub fn relays_of(&self, question: u64) -> impl Iterator<Item = &RelayRecord> {
        self.relays
            .iter()
            .filter(move |record| record.relayed.question == question)
    }

    /// The no responses recorded for the question, in no-response-number
    /// order.
    pub fn no_responses_of(&self, question: u64) -> impl Iterator<Item = &NoResponseRecord> {
        self.no_responses
            .iter()
            .filter(move |record| record.recorded.question == question)
    }

    /// The question's relay with the highest relay number.
    pub fn latest_relay(&self, question: u64) -> Option<&RelayRecord> {
        self.relays
            .iter()
            .rev()
            .find(|record| record.relayed.question == question)
    }

    /// The no response recorded against this relay number; at most one.
    pub fn no_response_for(&self, relay: u64) -> Option<&NoResponseRecord> {
        self.no_responses
            .iter()
            .find(|record| record.recorded.relay == relay)
    }

    /// Where the question stands, from these records alone (`None` for no
    /// such question): any recorded answer first, then the latest relay and
    /// whether it has a recorded no response. No clock, date, deadline,
    /// reading, decision, officialization or alignment fact is an input.
    pub fn question_status(&self, question: u64) -> Option<ClientQuestionStatus> {
        self.question(question)?;
        if self.answers_to(question).next().is_some() {
            return Some(ClientQuestionStatus::AnswerRecorded);
        }
        let Some(latest) = self.latest_relay(question) else {
            return Some(ClientQuestionStatus::Kept);
        };
        Some(if self.no_response_for(latest.relayed.relay).is_some() {
            ClientQuestionStatus::NoResponseRecorded
        } else {
            ClientQuestionStatus::Relayed
        })
    }

    /// The result relay with this number.
    pub fn result_relay(&self, result_relay: u64) -> Option<&ResultRelayRecord> {
        let index = usize::try_from(result_relay.checked_sub(1)?).ok()?;
        self.result_relays.get(index)
    }

    /// The result relay with the highest number. Relayed official versions
    /// never decrease, so it is also a relay of the highest relayed version.
    pub fn latest_result_relay(&self) -> Option<&ResultRelayRecord> {
        self.result_relays.last()
    }

    /// The result relays of one official version, in result-relay-number
    /// order.
    pub fn result_relays_of(
        &self,
        official_version: u64,
    ) -> impl Iterator<Item = &ResultRelayRecord> {
        self.result_relays
            .iter()
            .filter(move |record| record.relayed.official_version == official_version)
    }

    /// The client review response with this number.
    pub fn review(&self, review: u64) -> Option<&ReviewRecord> {
        let index = usize::try_from(review.checked_sub(1)?).ok()?;
        self.reviews.get(index)
    }

    /// The responses to one result relay, in review-number order.
    pub fn reviews_of(&self, result_relay: u64) -> impl Iterator<Item = &ReviewRecord> {
        self.reviews
            .iter()
            .filter(move |record| record.recorded.result_relay == result_relay)
    }

    /// The relay's current response: its last one, since every later
    /// response replaces the current one.
    pub fn current_review_of(&self, result_relay: u64) -> Option<&ReviewRecord> {
        self.reviews
            .iter()
            .rev()
            .find(|record| record.recorded.result_relay == result_relay)
    }

    /// The response that replaced this one, if any.
    pub fn replacement_of(&self, review: u64) -> Option<&ReviewRecord> {
        self.reviews.iter().find(|record| {
            record
                .recorded
                .replaces
                .as_ref()
                .is_some_and(|replaces| replaces.review() == review)
        })
    }

    /// The client's review of one official version: among the current
    /// responses to its relays, the one said last (the higher review number
    /// on the same day).
    pub fn version_review(&self, official_version: u64) -> Option<&ReviewRecord> {
        self.result_relays_of(official_version)
            .filter_map(|relay| self.current_review_of(relay.relayed.result_relay))
            .max_by_key(|record| (record.recorded.source_time_micros, record.recorded.review))
    }

    /// The client review status of the current official version, from the
    /// relay records alone: its own `version_review`, else that of the
    /// highest earlier official version with a current response, else
    /// `None`. No clock, elapsed time, decision, statement, alignment or
    /// official state is an input; without a recorded response it is always
    /// `None` (silence is never an acceptance).
    pub fn client_review_for(&self, current_official_version: u64) -> Option<&ReviewRecord> {
        self.version_review(current_official_version).or_else(|| {
            let past = self
                .result_relays
                .iter()
                .filter(|relay| {
                    relay.relayed.official_version < current_official_version
                        && self.current_review_of(relay.relayed.result_relay).is_some()
                })
                .map(|relay| relay.relayed.official_version)
                .max()?;
            self.version_review(past)
        })
    }

    pub(super) fn relay(&self, relay: u64) -> Option<&RelayRecord> {
        let index = usize::try_from(relay.checked_sub(1)?).ok()?;
        self.relays.get(index)
    }

    fn topic(&self) -> Option<Uuid> {
        self.questions
            .first()
            .map(|record| record.posed.topic_id)
            .or_else(|| {
                self.statements
                    .first()
                    .map(|record| record.recorded.topic_id)
            })
            .or_else(|| {
                self.result_relays
                    .first()
                    .map(|record| record.relayed.topic_id)
            })
    }

    pub(super) fn next_question(&self) -> Option<u64> {
        u64::try_from(self.questions.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    pub(super) fn next_statement(&self) -> Option<u64> {
        u64::try_from(self.statements.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    pub(super) fn next_relay(&self) -> Option<u64> {
        u64::try_from(self.relays.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    pub(super) fn next_no_response(&self) -> Option<u64> {
        u64::try_from(self.no_responses.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    pub(super) fn next_result_relay(&self) -> Option<u64> {
        u64::try_from(self.result_relays.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    pub(super) fn next_review(&self) -> Option<u64> {
        u64::try_from(self.reviews.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    fn statement_mut(&mut self, statement: u64) -> Option<&mut StatementRecord> {
        let index = usize::try_from(statement.checked_sub(1)?).ok()?;
        self.statements.get_mut(index)
    }
}

/// Fold one relay-stream event with its header event id; callers pass only
/// events from that stream, in order. A failed event leaves the state
/// untouched. A correction must name an existing statement by number and id
/// at its next wording version; a superseding statement must name an earlier
/// statement of the same kind (and question) that is not yet superseded, so
/// supersession chains never branch. A relay must name an existing question;
/// a no response must name an existing question and its latest relay, which
/// has no no response yet. Relay and no-response numbers follow the stream.
/// A result relay names a positive official and wording version (and a
/// positive reconsideration when relayed under reconsideration) not lower
/// than the previous result relay's official version.
pub fn evolve(
    state: &mut ClientRelayState,
    event_id: Uuid,
    event: &ClientRelayEvent,
) -> Result<(), ClientRelayError> {
    let version = state
        .version
        .checked_add(1)
        .ok_or(ClientRelayError::OutOfOrder)?;
    if state.topic().is_some_and(|topic| topic != event.topic_id()) {
        return Err(ClientRelayError::OutOfOrder);
    }
    match event {
        ClientRelayEvent::ClientQuestionPosed(posed) => {
            if state.next_question() != Some(posed.question) {
                return Err(ClientRelayError::OutOfOrder);
            }
            state.questions.push(QuestionRecord {
                event_id,
                posed: posed.clone(),
            });
        }
        ClientRelayEvent::ClientStatementRecorded(recorded) => {
            let source_known = match recorded.kind {
                ClientStatementKind::Answer { question } => state.question(question).is_some(),
                ClientStatementKind::Opinion => true,
            };
            if state.next_statement() != Some(recorded.statement)
                || !source_known
                || recorded.changes.as_ref().is_some_and(Vec::is_empty)
            {
                return Err(ClientRelayError::OutOfOrder);
            }
            let earlier = match recorded.supersedes {
                None => None,
                Some(number) => Some(
                    state
                        .statement_mut(number)
                        .filter(|earlier| {
                            number < recorded.statement
                                && earlier.superseded_by.is_none()
                                && earlier.recorded.kind == recorded.kind
                        })
                        .ok_or(ClientRelayError::OutOfOrder)?,
                ),
            };
            if let Some(earlier) = earlier {
                earlier.superseded_by = Some(recorded.statement);
            }
            state.statements.push(StatementRecord {
                event_id,
                recorded: recorded.clone(),
                version: 1,
                current: ClientWording {
                    quote: recorded.quote.clone(),
                    speaker: recorded.speaker.clone(),
                    channel: recorded.channel,
                    source_time_micros: recorded.source_time_micros,
                },
                corrections: Vec::new(),
                superseded_by: None,
            });
        }
        ClientRelayEvent::ClientStatementCorrected(corrected) => {
            let record = state
                .statement_mut(corrected.statement)
                .filter(|record| {
                    record.recorded.topic_id == corrected.topic_id
                        && record.recorded.statement_id == corrected.statement_id
                        && record.version.checked_add(1) == Some(corrected.version)
                })
                .ok_or(ClientRelayError::OutOfOrder)?;
            record.version = corrected.version;
            record.current = ClientWording {
                quote: corrected.quote.clone(),
                speaker: corrected.speaker.clone(),
                channel: corrected.channel,
                source_time_micros: corrected.source_time_micros,
            };
            record.corrections.push(CorrectionRecord {
                event_id,
                corrected: corrected.clone(),
            });
        }
        ClientRelayEvent::ClientQuestionRelayed(relayed) => {
            if state.next_relay() != Some(relayed.relay)
                || state.question(relayed.question).is_none()
            {
                return Err(ClientRelayError::OutOfOrder);
            }
            state.relays.push(RelayRecord {
                event_id,
                relayed: relayed.clone(),
            });
        }
        ClientRelayEvent::ClientNoResponseRecorded(recorded) => {
            let relay_of_question = state
                .relay(recorded.relay)
                .is_some_and(|relay| relay.relayed.question == recorded.question);
            let latest = state
                .latest_relay(recorded.question)
                .is_some_and(|relay| relay.relayed.relay == recorded.relay);
            if state.next_no_response() != Some(recorded.no_response)
                || state.question(recorded.question).is_none()
                || !relay_of_question
                || !latest
                || state.no_response_for(recorded.relay).is_some()
            {
                return Err(ClientRelayError::OutOfOrder);
            }
            state.no_responses.push(NoResponseRecord {
                event_id,
                recorded: recorded.clone(),
            });
        }
        ClientRelayEvent::ResultReviewRelayed(relayed) => {
            let reconsideration_known = match relayed.standing {
                RelayedOfficialStanding::UnderReconsideration {
                    reconsideration, ..
                } => reconsideration != 0,
                RelayedOfficialStanding::Current | RelayedOfficialStanding::NotCurrent { .. } => {
                    true
                }
            };
            let monotonic = state.latest_result_relay().is_none_or(|previous| {
                previous.relayed.official_version <= relayed.official_version
            });
            if state.next_result_relay() != Some(relayed.result_relay)
                || relayed.official_version == 0
                || relayed.wording_version == 0
                || !reconsideration_known
                || !monotonic
            {
                return Err(ClientRelayError::OutOfOrder);
            }
            state.result_relays.push(ResultRelayRecord {
                event_id,
                relayed: relayed.clone(),
            });
        }
        ClientRelayEvent::ClientReviewRecorded(recorded) => {
            let relay_matches = state
                .result_relay(recorded.result_relay)
                .is_some_and(|relay| relay.relayed.official_version == recorded.official_version);
            let current = state
                .current_review_of(recorded.result_relay)
                .map(|current| (current.recorded.review, current.recorded.recorder));
            let chain_holds = match (&recorded.replaces, current) {
                (None, None) => true,
                (Some(replaces), Some((review, recorder))) => {
                    replaces.review() == review
                        && match replaces {
                            ClientReviewReplaces::LaterResponse { .. } => true,
                            ClientReviewReplaces::Correction { .. } => {
                                recorder == recorded.recorder
                            }
                        }
                }
                (None, Some(_)) | (Some(_), None) => false,
            };
            let marks_hold = recorded
                .changes
                .as_ref()
                .is_none_or(|changes| !changes.is_empty() && !recorded.outcome.is_acceptance());
            if state.next_review() != Some(recorded.review)
                || !relay_matches
                || !chain_holds
                || !marks_hold
            {
                return Err(ClientRelayError::OutOfOrder);
            }
            state.reviews.push(ReviewRecord {
                event_id,
                recorded: recorded.clone(),
            });
        }
    }
    state.version = version;
    Ok(())
}
