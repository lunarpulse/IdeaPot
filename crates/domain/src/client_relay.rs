// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Client relay: the questions the team keeps for the client and what the
//! client actually said, recorded by topic members (FR-25).
//!
//! Every client relay fact of one topic lives on that topic's own relay stream
//! (`client_relay_stream_id`), never on the topic stream. Keeping a question
//! or recording an unmarked answer or opinion never moves the topic version,
//! the agreement or the official content. Question numbers and statement
//! numbers each count from 1 in relay-stream order and never change; answers
//! and opinions share the statement numbers. The client has no account: the
//! speaker is display text, and the author and recorder are the members who
//! wrote the record.
//!
//! A team interpretation is a claim that cites client statements
//! (`claim::ClientStatementCitation`); `cite_statements` resolves the
//! statement numbers a member chose against this relay state. The relay never
//! records interpretations itself.
//!
//! A recorder may mark, at recording time only, which of this topic's claims,
//! invariants or decision the client's words change (D5: the recorder picks;
//! nothing is inferred). A marked statement is the source of one
//! `ClientStatementRecorded` change cause (`context_cause`) that the same
//! batch advances the topic context with.
//!
//! Nothing is deleted or overwritten (D6-A). A transcription error is
//! corrected by the member who recorded the statement, with a reason, as a
//! new wording version of the same statement (`ClientStatementCorrected`);
//! the earlier wording stays as a past version. What the client said later
//! is a new statement that supersedes the earlier one
//! (`ClientStatementRecorded::supersedes`); the earlier one stays as what the
//! client said earlier. When the corrected or superseded statement had moved
//! the topic context or is cited by a current interpretation, the same batch
//! advances the context with `revision_cause`.
//!
//! The team also records that a member relayed a kept question to the client
//! (`ClientQuestionRelayed`: how and on which UTC date) and, against the
//! question's latest relay, that the client has not responded
//! (`ClientNoResponseRecorded`, with a reason). Relay numbers and no-response
//! numbers each count from 1 in relay-stream order, apart from question and
//! statement numbers. A recorded no response is not a statement, an answer,
//! an agreement or an acceptance, and never moves the topic context. A
//! question's status (`ClientRelayState::question_status`) follows from these
//! records alone: no clock, deadline, elapsed time, reading, team agreement
//! or officialization ever changes it, and only a recorded client answer
//! ends "unconfirmed by client".
//!
//! A member also records that they relayed the current official result to
//! the client (`ResultReviewRelayed`): which official version (its record's
//! event id and versions), its official standing at that moment, how and on
//! which UTC date. Nothing is sent from the system, and a relay is never the
//! client's response or acceptance. Result relay numbers count from 1 in
//! relay-stream order, apart from every other number, and the relayed
//! official version never decreases. Whether a relay is still current
//! follows from `result_relay_currency` alone.
//!
//! Against one result relay, a member records the client's explicit review
//! response (`ClientReviewRecorded`): accepted, accepted with conditions,
//! not accepted or changes requested, in the client's words, with who said
//! it, how and on which UTC date, and optionally one topic-members material
//! at its current version as evidence. A response binds to the relay's
//! official version only. Review numbers count from 1 in relay-stream order,
//! apart from every other number. A relay has at most one current response:
//! a later response must name the current one it replaces, as the client's
//! later response or as its recorder's correction (with a reason), so the
//! last response of a relay is its current one and nothing is deleted. Only
//! a recorded response is ever the client's review: no silence, time,
//! relay, team agreement or officialization is (`client_review_for`). A
//! response that did not accept or requested changes may mark what it
//! changes (`review_context_cause`), like a client statement.
use crate::access::TopicAccessFacts;
use crate::cause::{ChangeCause, ChangeCauseKind, ChangeTarget};
use crate::claim::{ClientStatementCitation, MaterialCitation};
use crate::topic::ContentRef;
use ideapot_kernel::canonical::{CanonicalEncode, CanonicalEncoder};
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// Stable namespace for the one client relay stream of each topic, distinct
/// from the decision, official, execution, scope objection, policy and
/// notification namespaces.
pub const CLIENT_RELAY_NAMESPACE: Uuid = Uuid::from_bytes([
    0x4a, 0x71, 0xc2, 0x0d, 0x6e, 0x93, 0x5b, 0x27, 0x8e, 0x63, 0x6c, 0x69, 0x65, 0x6e, 0x74, 0x72,
]);

/// How far past the recording time the date the client said it (or the date
/// a question was relayed or a response checked for) may lie: one day, so a
/// UTC date that reads as "tomorrow" in the recorder's time zone is still
/// accepted.
pub const SOURCE_TIME_LEEWAY_MICROS: i64 = 86_400_000_000;

/// How many existing records one client statement may mark as changed.
pub const MAX_CONTEXT_TARGETS: usize = 8;

pub fn client_relay_stream_id(topic_id: Uuid) -> Uuid {
    Uuid::new_v5(&CLIENT_RELAY_NAMESPACE, topic_id.as_bytes())
}

/// How the client said it, or how a question was relayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientChannel {
    Meeting,
    Call,
    Email,
    Message,
    Other,
}

impl CanonicalEncode for ClientChannel {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.encode_enum_tag(match self {
            Self::Meeting => "Meeting",
            Self::Call => "Call",
            Self::Email => "Email",
            Self::Message => "Message",
            Self::Other => "Other",
        });
    }
}

/// What a client statement is: an answer to a kept question, or an opinion
/// the client volunteered without being asked. Both share one statement
/// number sequence and the same source fields.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientStatementKind {
    Answer { question: u64 },
    Opinion,
}

impl CanonicalEncode for ClientStatementKind {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Answer { question } => {
                enc.field("kind", "Answer");
                enc.field("question", question);
            }
            Self::Opinion => enc.field("kind", "Opinion"),
        }
        enc.finish_map();
    }
}

/// One existing record the recorder marks as changed by the client's words,
/// at the version the recorder saw. The decision is the topic's one decision
/// and is addressed by its wording version only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientContextMark {
    Claim {
        id: Uuid,
        version: u64,
    },
    Invariant {
        id: Uuid,
        version: u64,
    },
    /// `version` is the current decision wording version.
    Decision {
        version: u64,
    },
}

/// One recorded target of a marked statement, at its version when the
/// statement was recorded. The canonical shape is the `ChangeTarget` map
/// (`id`, `kind`) plus `version`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientContextTarget {
    Claim {
        id: Uuid,
        version: u64,
    },
    Invariant {
        id: Uuid,
        version: u64,
    },
    /// `id` is the topic's `decision_stream_id`; `version` its wording
    /// version.
    Decision {
        id: Uuid,
        version: u64,
    },
}

impl CanonicalEncode for ClientContextTarget {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        let (kind, id, version) = match self {
            Self::Claim { id, version } => ("Claim", id, version),
            Self::Invariant { id, version } => ("Invariant", id, version),
            Self::Decision { id, version } => ("Decision", id, version),
        };
        enc.begin_map();
        enc.field("id", id);
        enc.field("kind", kind);
        enc.field("version", version);
        enc.finish_map();
    }
}

/// What a statement may mark, from one snapshot of the topic: its claims in
/// claim record order, its invariants in proposal order, each with its
/// current version, and its decision (`decision_stream_id`, current wording
/// version) when there is one. Nothing else (materials, the key question,
/// the topic purpose, AI output, other topics) can be a target.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientContextFacts {
    pub claims: Vec<(Uuid, u64)>,
    pub invariants: Vec<(Uuid, u64)>,
    pub decision: Option<(Uuid, u64)>,
}

/// A topic member keeps a question the team wants to confirm with the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientQuestionPosed {
    /// The topic's question number, from 1, in relay-stream order.
    pub question: u64,
    pub topic_id: Uuid,
    /// The topic version of the snapshot the question was kept at.
    pub topic_version: u64,
    pub author: Uuid,
    pub body: ContentRef,
}

impl CanonicalEncode for ClientQuestionPosed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("author", &self.author);
        enc.field("body", &self.body);
        enc.field("event_type", "ClientQuestionPosed");
        enc.field("question", &self.question);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// A topic member records what the client said, verbatim, with who said it
/// (display text, not an account), how and on which UTC date.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientStatementRecorded {
    /// The topic's statement number, from 1, in relay-stream order.
    pub statement: u64,
    /// The statement's entity id; only a cause target and a claim citation,
    /// never shown.
    pub statement_id: Uuid,
    pub topic_id: Uuid,
    /// The topic version of the snapshot the statement was recorded at.
    pub topic_version: u64,
    pub kind: ClientStatementKind,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    /// UTC midnight of the day the client said it.
    pub source_time_micros: i64,
    pub recorder: Uuid,
    /// `None` = not marked as changing the existing context (every unmarked
    /// statement, absent from the canonical bytes); `Some` = 1..=8 marked
    /// targets, claims in record order, then invariants in proposal order,
    /// then the decision, each at its version when recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changes: Option<Vec<ClientContextTarget>>,
    /// The number of the earlier statement of the same kind (and question)
    /// this one supersedes: what the client said later. `None` (every
    /// statement recorded on its own) is absent from the canonical bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<u64>,
}

impl CanonicalEncode for ClientStatementRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("changes", &self.changes);
        enc.field("channel", &self.channel);
        enc.field("event_type", "ClientStatementRecorded");
        enc.field("kind", &self.kind);
        enc.field("quote", &self.quote);
        enc.field("recorder", &self.recorder);
        enc.field("source_time_micros", &self.source_time_micros);
        enc.field("speaker", &self.speaker);
        enc.field("statement", &self.statement);
        enc.field("statement_id", &self.statement_id);
        enc.field("supersedes", &self.supersedes);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// The recorder of a statement corrects a transcription error: the whole
/// wording (the client's words, who said it, how and when) as the
/// statement's next wording version, with the reason. The kind, the question
/// and the marks of the statement never change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientStatementCorrected {
    /// The corrected statement's number.
    pub statement: u64,
    /// The corrected statement's entity id.
    pub statement_id: Uuid,
    pub topic_id: Uuid,
    /// The topic version of the snapshot the correction was decided at.
    pub topic_version: u64,
    /// The new wording version: the statement's previous one plus 1 (≥ 2).
    pub version: u64,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    /// UTC midnight of the day the client said it.
    pub source_time_micros: i64,
    pub reason: ContentRef,
    /// Who corrected it: always the statement's recorder today, kept as its
    /// own attributed fact.
    pub corrected_by: Uuid,
}

impl CanonicalEncode for ClientStatementCorrected {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("channel", &self.channel);
        enc.field("corrected_by", &self.corrected_by);
        enc.field("event_type", "ClientStatementCorrected");
        enc.field("quote", &self.quote);
        enc.field("reason", &self.reason);
        enc.field("source_time_micros", &self.source_time_micros);
        enc.field("speaker", &self.speaker);
        enc.field("statement", &self.statement);
        enc.field("statement_id", &self.statement_id);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("version", &self.version);
        enc.finish_map();
    }
}

/// A topic member records that they relayed a kept question to the client:
/// how and on which UTC date. Nothing is sent from the system; the record is
/// the member's own account. The relayer is always the recording member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientQuestionRelayed {
    /// The topic's relay number, from 1, in relay-stream order.
    pub relay: u64,
    pub question: u64,
    pub topic_id: Uuid,
    /// The topic version of the snapshot the relay was recorded at.
    pub topic_version: u64,
    pub channel: ClientChannel,
    /// UTC midnight of the day the question was relayed.
    pub relayed_on_micros: i64,
    pub relayer: Uuid,
}

impl CanonicalEncode for ClientQuestionRelayed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("channel", &self.channel);
        enc.field("event_type", "ClientQuestionRelayed");
        enc.field("question", &self.question);
        enc.field("relay", &self.relay);
        enc.field("relayed_on_micros", &self.relayed_on_micros);
        enc.field("relayer", &self.relayer);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// A topic member records that the client has not responded to the latest
/// relay of a question, with why. It is not a statement, an answer, an
/// agreement or an acceptance; a later client answer can still be recorded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientNoResponseRecorded {
    /// The topic's no-response number, from 1, in relay-stream order.
    pub no_response: u64,
    pub question: u64,
    /// The relay number this no response is about: the question's latest
    /// relay when it was recorded.
    pub relay: u64,
    pub topic_id: Uuid,
    /// The topic version of the snapshot the no response was recorded at.
    pub topic_version: u64,
    /// UTC midnight of the day the member checked for a response.
    pub checked_on_micros: i64,
    pub reason: ContentRef,
    pub recorder: Uuid,
}

impl CanonicalEncode for ClientNoResponseRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("checked_on_micros", &self.checked_on_micros);
        enc.field("event_type", "ClientNoResponseRecorded");
        enc.field("no_response", &self.no_response);
        enc.field("question", &self.question);
        enc.field("reason", &self.reason);
        enc.field("recorder", &self.recorder);
        enc.field("relay", &self.relay);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

/// The official standing of the relayed official version when the relay was
/// recorded, mapped one to one from the official agreement state: current,
/// under reconsideration since a topic version, or no longer the current
/// agreement after a topic version.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum RelayedOfficialStanding {
    Current,
    UnderReconsideration {
        reconsideration: u64,
        since_topic_version: u64,
    },
    NotCurrent {
        agreed_topic_version: u64,
    },
}

impl CanonicalEncode for RelayedOfficialStanding {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Current => enc.field("kind", "Current"),
            Self::UnderReconsideration {
                reconsideration,
                since_topic_version,
            } => {
                enc.field("kind", "UnderReconsideration");
                enc.field("reconsideration", reconsideration);
                enc.field("since_topic_version", since_topic_version);
            }
            Self::NotCurrent {
                agreed_topic_version,
            } => {
                enc.field("agreed_topic_version", agreed_topic_version);
                enc.field("kind", "NotCurrent");
            }
        }
        enc.finish_map();
    }
}

/// A topic member records that they relayed the current official result to
/// the client: the official record (its header event id and versions), its
/// standing at that moment, how and on which UTC date. Nothing is sent from
/// the system; the official wording, conditions and uncertainty are read
/// from the official record, never copied here. The relayer is always the
/// recording member.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultReviewRelayed {
    /// The topic's result relay number, from 1, in relay-stream order.
    pub result_relay: u64,
    pub topic_id: Uuid,
    /// The topic version of the snapshot the relay was recorded at.
    pub topic_version: u64,
    /// The header event id of the relayed `DecisionOfficialized`.
    pub official_event_id: Uuid,
    pub official_version: u64,
    /// The decision wording version of the relayed official record.
    pub wording_version: u64,
    /// The topic version the relayed official record was agreed at.
    pub official_topic_version: u64,
    pub standing: RelayedOfficialStanding,
    pub channel: ClientChannel,
    /// UTC midnight of the day the result was relayed.
    pub relayed_on_micros: i64,
    pub relayer: Uuid,
}

impl CanonicalEncode for ResultReviewRelayed {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("channel", &self.channel);
        enc.field("event_type", "ResultReviewRelayed");
        enc.field("official_event_id", &self.official_event_id);
        enc.field("official_topic_version", &self.official_topic_version);
        enc.field("official_version", &self.official_version);
        enc.field("relayed_on_micros", &self.relayed_on_micros);
        enc.field("relayer", &self.relayer);
        enc.field("result_relay", &self.result_relay);
        enc.field("standing", &self.standing);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.field("wording_version", &self.wording_version);
        enc.finish_map();
    }
}

/// What the client said about a relayed official version. Only a recorded
/// response is ever an acceptance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientReviewOutcome {
    Accepted,
    /// Accepted with the conditions the client stated.
    ConditionallyAccepted {
        conditions: ContentRef,
    },
    NotAccepted,
    ChangeRequested,
}

impl ClientReviewOutcome {
    /// Accepted, with or without conditions.
    pub fn is_acceptance(&self) -> bool {
        matches!(self, Self::Accepted | Self::ConditionallyAccepted { .. })
    }

    /// Not accepted or changes requested: the only outcomes that may mark
    /// what they change in the existing context.
    pub fn allows_context_marks(&self) -> bool {
        matches!(self, Self::NotAccepted | Self::ChangeRequested)
    }
}

impl CanonicalEncode for ClientReviewOutcome {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::Accepted => enc.field("kind", "Accepted"),
            Self::ConditionallyAccepted { conditions } => {
                enc.field("conditions", conditions);
                enc.field("kind", "ConditionallyAccepted");
            }
            Self::NotAccepted => enc.field("kind", "NotAccepted"),
            Self::ChangeRequested => enc.field("kind", "ChangeRequested"),
        }
        enc.finish_map();
    }
}

/// How a response replaces the current response of the same relay: what the
/// client said later (any member may record it), or its recorder's
/// correction of a transcription error, with a reason.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientReviewReplaces {
    LaterResponse { review: u64 },
    Correction { review: u64, reason: ContentRef },
}

impl ClientReviewReplaces {
    /// The number of the replaced response.
    pub fn review(&self) -> u64 {
        match self {
            Self::LaterResponse { review } | Self::Correction { review, .. } => *review,
        }
    }
}

impl CanonicalEncode for ClientReviewReplaces {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        match self {
            Self::LaterResponse { review } => {
                enc.field("kind", "LaterResponse");
                enc.field("review", review);
            }
            Self::Correction { review, reason } => {
                enc.field("kind", "Correction");
                enc.field("reason", reason);
                enc.field("review", review);
            }
        }
        enc.finish_map();
    }
}

/// A topic member records the client's explicit review response to one
/// result relay, verbatim, with who said it (display text, not an account),
/// how and on which UTC date, bound to the relay's official version only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientReviewRecorded {
    /// The topic's review number, from 1, in relay-stream order.
    pub review: u64,
    /// The response's entity id; only a cause target, never shown.
    pub review_id: Uuid,
    pub topic_id: Uuid,
    /// The topic version of the snapshot the response was recorded at.
    pub topic_version: u64,
    /// The result relay the response is about.
    pub result_relay: u64,
    /// That relay's official version.
    pub official_version: u64,
    pub outcome: ClientReviewOutcome,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    /// UTC midnight of the day the client responded.
    pub source_time_micros: i64,
    /// One topic-members material at its current version when recorded.
    pub evidence: Option<MaterialCitation>,
    /// The relay's previous current response this one replaces.
    pub replaces: Option<ClientReviewReplaces>,
    /// `None` = not marked as changing the existing context; `Some` = 1..=8
    /// marked targets (only for a response that did not accept or requested
    /// changes), normalized like a client statement's.
    pub changes: Option<Vec<ClientContextTarget>>,
    pub recorder: Uuid,
}

impl CanonicalEncode for ClientReviewRecorded {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        enc.begin_map();
        enc.field("changes", &self.changes);
        enc.field("channel", &self.channel);
        enc.field("event_type", "ClientReviewRecorded");
        enc.field("evidence", &self.evidence);
        enc.field("official_version", &self.official_version);
        enc.field("outcome", &self.outcome);
        enc.field("quote", &self.quote);
        enc.field("recorder", &self.recorder);
        enc.field("replaces", &self.replaces);
        enc.field("result_relay", &self.result_relay);
        enc.field("review", &self.review);
        enc.field("review_id", &self.review_id);
        enc.field("source_time_micros", &self.source_time_micros);
        enc.field("speaker", &self.speaker);
        enc.field("topic_id", &self.topic_id);
        enc.field("topic_version", &self.topic_version);
        enc.finish_map();
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ClientRelayEvent {
    ClientQuestionPosed(ClientQuestionPosed),
    ClientStatementRecorded(ClientStatementRecorded),
    ClientStatementCorrected(ClientStatementCorrected),
    ClientQuestionRelayed(ClientQuestionRelayed),
    ClientNoResponseRecorded(ClientNoResponseRecorded),
    ResultReviewRelayed(ResultReviewRelayed),
    ClientReviewRecorded(ClientReviewRecorded),
}

impl ClientRelayEvent {
    pub fn topic_id(&self) -> Uuid {
        match self {
            Self::ClientQuestionPosed(e) => e.topic_id,
            Self::ClientStatementRecorded(e) => e.topic_id,
            Self::ClientStatementCorrected(e) => e.topic_id,
            Self::ClientQuestionRelayed(e) => e.topic_id,
            Self::ClientNoResponseRecorded(e) => e.topic_id,
            Self::ResultReviewRelayed(e) => e.topic_id,
            Self::ClientReviewRecorded(e) => e.topic_id,
        }
    }
}

impl CanonicalEncode for ClientRelayEvent {
    fn encode(&self, enc: &mut CanonicalEncoder) {
        match self {
            Self::ClientQuestionPosed(e) => e.encode(enc),
            Self::ClientStatementRecorded(e) => e.encode(enc),
            Self::ClientStatementCorrected(e) => e.encode(enc),
            Self::ClientQuestionRelayed(e) => e.encode(enc),
            Self::ClientNoResponseRecorded(e) => e.encode(enc),
            Self::ResultReviewRelayed(e) => e.encode(enc),
            Self::ClientReviewRecorded(e) => e.encode(enc),
        }
    }
}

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

    fn relay(&self, relay: u64) -> Option<&RelayRecord> {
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

    fn next_question(&self) -> Option<u64> {
        u64::try_from(self.questions.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    fn next_statement(&self) -> Option<u64> {
        u64::try_from(self.statements.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    fn next_relay(&self) -> Option<u64> {
        u64::try_from(self.relays.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    fn next_no_response(&self) -> Option<u64> {
        u64::try_from(self.no_responses.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    fn next_result_relay(&self) -> Option<u64> {
        u64::try_from(self.result_relays.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    fn next_review(&self) -> Option<u64> {
        u64::try_from(self.reviews.len())
            .ok()
            .and_then(|count| count.checked_add(1))
    }

    fn statement_mut(&mut self, statement: u64) -> Option<&mut StatementRecord> {
        let index = usize::try_from(statement.checked_sub(1)?).ok()?;
        self.statements.get_mut(index)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PoseClientQuestion {
    pub topic_id: Uuid,
    pub author: Uuid,
    pub body: ContentRef,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientAnswer {
    pub topic_id: Uuid,
    pub statement_id: Uuid,
    pub recorder: Uuid,
    pub question: u64,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
    /// What the recorder marks as changed by the client's words, in request
    /// order; empty when the answer changes nothing.
    pub changes: Vec<ClientContextMark>,
}

/// Records what the client said on their own, not as an answer to a kept
/// question; the same source fields and optional marks as an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientOpinion {
    pub topic_id: Uuid,
    pub statement_id: Uuid,
    pub recorder: Uuid,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
    /// What the recorder marks as changed by the client's words, in request
    /// order; empty when the opinion changes nothing.
    pub changes: Vec<ClientContextMark>,
}

/// The recorder corrects a transcription error in one statement: the whole
/// new wording and the reason, against the wording version on screen.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorrectClientStatement {
    pub topic_id: Uuid,
    /// The corrected statement's number.
    pub statement: u64,
    /// The wording version the corrector saw.
    pub version: u64,
    pub corrected_by: Uuid,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    pub reason: ContentRef,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

/// Records what the client said later instead of one earlier statement: a
/// new statement of the same kind (and question) that supersedes it, with
/// the same source fields and optional marks as an answer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SupersedeClientStatement {
    pub topic_id: Uuid,
    pub statement_id: Uuid,
    pub recorder: Uuid,
    /// The number of the statement the new one supersedes.
    pub supersedes: u64,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    pub source_time_micros: i64,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
    /// What the recorder marks as changed by the client's words, in request
    /// order; empty when the new statement itself changes nothing.
    pub changes: Vec<ClientContextMark>,
}

/// Records that the recording member relayed a kept question to the client,
/// how and on which UTC date.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientQuestionRelayed {
    pub topic_id: Uuid,
    /// The recording member, who relayed the question.
    pub relayer: Uuid,
    pub question: u64,
    pub channel: ClientChannel,
    /// UTC midnight of the day the question was relayed.
    pub relayed_on_micros: i64,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

/// Records that the client has not responded to the question's latest relay
/// (`relay`, the one on screen), with why.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientNoResponse {
    pub topic_id: Uuid,
    pub recorder: Uuid,
    pub question: u64,
    pub relay: u64,
    /// UTC midnight of the day the member checked for a response.
    pub checked_on_micros: i64,
    pub reason: ContentRef,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

/// The current official version as one snapshot shows it, for a result
/// relay decision and its currency: the latest official record's header
/// event id and versions, the UTC midnight of the day it was officialized
/// (its header `recorded_at`), and its official standing now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CurrentOfficialFacts {
    pub official_event_id: Uuid,
    pub official_version: u64,
    pub wording_version: u64,
    pub official_topic_version: u64,
    pub officialized_on_micros: i64,
    pub standing: RelayedOfficialStanding,
}

/// Records that the recording member relayed the current official result to
/// the client, how and on which UTC date, against the official version and
/// standing the relay preview showed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecordResultReviewRelay {
    pub topic_id: Uuid,
    /// The recording member, who relayed the result.
    pub relayer: Uuid,
    /// The official version the preview showed.
    pub official_version: u64,
    /// The official standing the preview showed.
    pub standing: RelayedOfficialStanding,
    pub channel: ClientChannel,
    /// UTC midnight of the day the result was relayed.
    pub relayed_on_micros: i64,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

/// From one snapshot, the materials a review response may cite as evidence:
/// this topic's materials every member can see (topic-members audience),
/// neither withdrawn nor otherwise unavailable, each at its current version.
/// The same for every current member.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ReviewEvidenceFacts {
    /// `(material_id, current version)`.
    pub citable: Vec<(Uuid, u64)>,
}

/// Records the client's explicit review response to one result relay.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordClientReview {
    pub topic_id: Uuid,
    pub review_id: Uuid,
    pub recorder: Uuid,
    pub result_relay: u64,
    pub outcome: ClientReviewOutcome,
    pub quote: ContentRef,
    pub speaker: ContentRef,
    pub channel: ClientChannel,
    /// UTC midnight of the day the client responded.
    pub source_time_micros: i64,
    pub evidence: Option<MaterialCitation>,
    /// The relay's current response on screen, when there is one.
    pub replaces: Option<ClientReviewReplaces>,
    /// What the recorder marks as changed, in request order; empty when the
    /// response changes nothing.
    pub changes: Vec<ClientContextMark>,
    /// The command's recording time; the header `recorded_at` of the event.
    pub recorded_at_micros: i64,
}

/// Whether what the client heard in a result relay is still the current
/// official content.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResultRelayCurrency {
    /// The relayed official version is current, with no reconsideration
    /// opened since the relay.
    Current,
    /// The relayed official version is current, and reconsideration
    /// `reconsideration` (open since `since_topic_version`) opened after the
    /// relay.
    ReconsideredSince {
        reconsideration: u64,
        since_topic_version: u64,
    },
    /// A later official version is current.
    Replaced { current_official_version: u64 },
}

/// How many client statements one claim may cite as the statements it
/// interprets.
pub const MAX_CITED_STATEMENTS: usize = 8;

/// One client statement a claim cites, by the statement number members see
/// and the wording version they saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StatementCite {
    pub statement: u64,
    pub version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ClientRelayError {
    NotMember,
    NoSuchQuestion,
    SaidAfterRecording,
    InvalidContentReference,
    Conflict,
    /// The stored relay stream violates its own ordering rules.
    OutOfOrder,
    TooManyContextTargets,
    DuplicateContextTarget,
    /// Not one of this topic's claims, invariants or decision, or a version 0.
    NoSuchContextTarget,
    TooManyCitedStatements,
    DuplicateCitedStatement,
    /// Not a statement on this topic's relay, or a version 0.
    NoSuchClientStatement,
    /// The statement to correct or supersede is not one of this topic's.
    NoSuchStatement,
    /// Only the statement's recorder may correct it.
    NotRecorder,
    /// A statement is superseded at most once.
    AlreadySuperseded,
    /// The relay date lies past the recording time plus the leeway.
    RelayedAfterRecording,
    /// The checked date lies past the recording time plus the leeway.
    CheckedAfterRecording,
    /// A no response is recorded only for a question without an answer.
    AlreadyAnswered,
    /// A no response needs a recorded relay of the question.
    NotRelayed,
    /// Not a relay of this question (or relay 0).
    NoSuchRelay,
    /// The latest relay already has its one no response.
    NoResponseAlreadyRecorded,
    /// The checked date lies before the latest relay's date.
    CheckedBeforeRelay,
    /// A result relay needs official content.
    NoOfficialContent,
    /// The result relay date lies past the recording time plus the leeway.
    ResultRelayedAfterRecording,
    /// The result relay date lies before the day the official version was
    /// officialized.
    RelayedBeforeOfficialization,
    /// Not a result relay of this topic (or relay 0).
    NoSuchResultRelay,
    /// Not a response to this relay (or response 0).
    NoSuchReview,
    /// Only a response's recorder may correct it.
    NotTheReviewRecorder,
    /// The response date lies before the day the result was relayed.
    ReviewSaidBeforeRelay,
    /// Only a response that did not accept or requested changes may mark.
    ContextMarksNotAllowed,
    /// Not a material every topic member can see, at a positive version.
    NoSuchEvidence,
}

impl core::fmt::Display for ClientRelayError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotMember => {
                "Only a current topic member can record client questions and answers."
            }
            Self::NoSuchQuestion => "There is no such client question in this topic.",
            Self::SaidAfterRecording => "The date the client said it cannot be later than today.",
            Self::InvalidContentReference => {
                "Client relay content references require a positive version."
            }
            Self::Conflict => "Conflict: the topic or the client relay has changed.",
            Self::OutOfOrder => "The client relay record is out of order.",
            Self::TooManyContextTargets => "Mark at most 8 records the client's words change.",
            Self::DuplicateContextTarget => {
                "Mark each claim, invariant or the decision only once."
            }
            Self::NoSuchContextTarget => {
                "Choose what the client's words change from this topic's claims, invariants and decision."
            }
            Self::TooManyCitedStatements => "Cite at most 8 client statements.",
            Self::DuplicateCitedStatement => "Cite each client statement only once.",
            Self::NoSuchClientStatement => {
                "Choose client statements recorded in this topic's client relay (S-11)."
            }
            Self::NoSuchStatement => "There is no such client statement in this topic.",
            Self::NotRecorder => {
                "Only the member who recorded this client statement can correct it."
            }
            Self::AlreadySuperseded => {
                "This client statement was already superseded. Record what the client said later against the latest statement."
            }
            Self::RelayedAfterRecording => {
                "The date the question was relayed cannot be later than today."
            }
            Self::CheckedAfterRecording => {
                "The date you checked for a response cannot be later than today."
            }
            Self::AlreadyAnswered => {
                "A client answer to this question is already recorded; record no response only for an unanswered question."
            }
            Self::NotRelayed => {
                "Record that this question was relayed to the client before recording no response."
            }
            Self::NoSuchRelay => "There is no such relay of this question.",
            Self::NoResponseAlreadyRecorded => {
                "No response is already recorded for the latest relay of this question. Record a new relay first."
            }
            Self::CheckedBeforeRelay => {
                "The date you checked for a response cannot be earlier than the date of the latest relay."
            }
            Self::NoOfficialContent => {
                "There is no official content to relay yet. A result can be relayed to the client only after the decision is officialized."
            }
            Self::ResultRelayedAfterRecording => {
                "The date the result was relayed cannot be later than today."
            }
            Self::RelayedBeforeOfficialization => {
                "The date the result was relayed cannot be earlier than the day this official version was officialized."
            }
            Self::NoSuchResultRelay => "There is no such result relay in this topic.",
            Self::NoSuchReview => "There is no such client response to this relay.",
            Self::NotTheReviewRecorder => {
                "Only the member who recorded a client response can correct it. If the client said something new, record it as the client's later response."
            }
            Self::ReviewSaidBeforeRelay => {
                "The date the client responded cannot be earlier than the day the result was relayed."
            }
            Self::ContextMarksNotAllowed => {
                "Mark what the client's response changes only when the client did not accept or requested changes."
            }
            Self::NoSuchEvidence => {
                "Choose evidence from this topic's materials that every topic member can see."
            }
        })
    }
}

impl std::error::Error for ClientRelayError {}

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

fn is_member(facts: &TopicAccessFacts, topic_id: Uuid, principal: Uuid) -> bool {
    topic_id == facts.topic_id && facts.members.contains(&principal)
}

/// Keeps a question for the client: any current topic member may.
pub fn decide_pose(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    command: PoseClientQuestion,
) -> Result<ClientQuestionPosed, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.author) {
        return Err(ClientRelayError::NotMember);
    }
    if command.body.version == 0 {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let question = state.next_question().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientQuestionPosed {
        question,
        topic_id: command.topic_id,
        topic_version: facts.version,
        author: command.author,
        body: command.body,
    })
}

/// The change cause a marked statement carries: `None` for an unmarked one,
/// whatever its kind. The record-answer and record-opinion commands, the
/// cause readers and later entries all build the cause here.
pub fn context_cause(event_id: Uuid, recorded: &ClientStatementRecorded) -> Option<ChangeCause> {
    recorded.changes.as_ref()?;
    Some(revision_cause(event_id, recorded.statement_id))
}

/// What decides, from one snapshot, whether a correction or supersession of a
/// statement moves the topic context: `advanced` when a topic-stream
/// `TopicContextAdvanced` already names the statement as its
/// `ClientStatementRecorded` cause target; `citing_claims` = this topic's
/// claims whose current interpretation cites the statement, in claim record
/// order, each with its claim stream version.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientRevisionFacts {
    pub advanced: bool,
    pub citing_claims: Vec<(Uuid, u64)>,
}

/// A correction or supersession moves the topic context when the statement
/// already moved it or a current interpretation cites it (D5: no inference).
pub fn revision_advances(facts: &ClientRevisionFacts) -> bool {
    facts.advanced || !facts.citing_claims.is_empty()
}

/// The one `ClientStatementRecorded` change cause of a client statement event:
/// for a correction the corrected statement's id and the correction event,
/// for a supersession (and a marked statement) the new statement's id and its
/// recording event, so one source event carries one cause.
pub fn revision_cause(event_id: Uuid, statement_id: Uuid) -> ChangeCause {
    ChangeCause {
        kind: ChangeCauseKind::ClientStatementRecorded,
        target: ChangeTarget::ClientStatement { id: statement_id },
        event_id,
    }
}

/// The input-only checks of a statement's marks, needing no topic state: at
/// most `MAX_CONTEXT_TARGETS`, each claim, invariant or the decision at most
/// once, and no version 0. The commands run it before any port call;
/// `decide_record_answer` and `decide_record_opinion` run it again in their
/// own order.
pub fn check_context_marks(marks: &[ClientContextMark]) -> Result<(), ClientRelayError> {
    if marks.len() > MAX_CONTEXT_TARGETS {
        return Err(ClientRelayError::TooManyContextTargets);
    }
    for (index, mark) in marks.iter().enumerate() {
        if marks[..index].iter().any(|seen| same_target(seen, mark)) {
            return Err(ClientRelayError::DuplicateContextTarget);
        }
    }
    if marks.iter().any(|mark| mark_version(mark) == 0) {
        return Err(ClientRelayError::NoSuchContextTarget);
    }
    Ok(())
}

fn same_target(a: &ClientContextMark, b: &ClientContextMark) -> bool {
    match (a, b) {
        (ClientContextMark::Claim { id: a, .. }, ClientContextMark::Claim { id: b, .. })
        | (
            ClientContextMark::Invariant { id: a, .. },
            ClientContextMark::Invariant { id: b, .. },
        ) => a == b,
        (ClientContextMark::Decision { .. }, ClientContextMark::Decision { .. }) => true,
        _ => false,
    }
}

fn mark_version(mark: &ClientContextMark) -> u64 {
    match *mark {
        ClientContextMark::Claim { version, .. }
        | ClientContextMark::Invariant { version, .. }
        | ClientContextMark::Decision { version } => version,
    }
}

/// The current version of the marked record in the facts, `None` when it is
/// not one of this topic's claims, invariants or decision.
fn current_version(context: &ClientContextFacts, mark: &ClientContextMark) -> Option<u64> {
    let find = |records: &[(Uuid, u64)], id: Uuid| {
        records
            .iter()
            .find(|(record, _)| *record == id)
            .map(|(_, version)| *version)
    };
    match *mark {
        ClientContextMark::Claim { id, .. } => find(&context.claims, id),
        ClientContextMark::Invariant { id, .. } => find(&context.invariants, id),
        ClientContextMark::Decision { .. } => context.decision.map(|(_, version)| version),
    }
}

/// Checks the marks against the facts and returns the normalized targets:
/// claims in record order, then invariants in proposal order, then the
/// decision. Every mark must name an existing record before any version is
/// compared, so an unknown id always wins over a stale one.
fn context_targets(
    context: &ClientContextFacts,
    marks: &[ClientContextMark],
) -> Result<Option<Vec<ClientContextTarget>>, ClientRelayError> {
    check_context_marks(marks)?;
    if marks.is_empty() {
        return Ok(None);
    }
    let mut current = Vec::with_capacity(marks.len());
    for mark in marks {
        current.push(current_version(context, mark).ok_or(ClientRelayError::NoSuchContextTarget)?);
    }
    if marks
        .iter()
        .zip(&current)
        .any(|(mark, version)| mark_version(mark) != *version)
    {
        return Err(ClientRelayError::Conflict);
    }
    let marked = |target: &ClientContextMark| marks.iter().any(|mark| same_target(mark, target));
    let mut targets = Vec::with_capacity(marks.len());
    for &(id, version) in &context.claims {
        if marked(&ClientContextMark::Claim { id, version }) {
            targets.push(ClientContextTarget::Claim { id, version });
        }
    }
    for &(id, version) in &context.invariants {
        if marked(&ClientContextMark::Invariant { id, version }) {
            targets.push(ClientContextTarget::Invariant { id, version });
        }
    }
    if let Some((id, version)) = context
        .decision
        .filter(|&(_, version)| marked(&ClientContextMark::Decision { version }))
    {
        targets.push(ClientContextTarget::Decision { id, version });
    }
    Ok(Some(targets))
}

/// What an answer, an opinion and a superseding statement share, checked in
/// one order by `decide_statement` after each command's own membership (and
/// question or superseded statement) check.
struct StatementDraft {
    topic_id: Uuid,
    statement_id: Uuid,
    recorder: Uuid,
    kind: ClientStatementKind,
    quote: ContentRef,
    speaker: ContentRef,
    channel: ClientChannel,
    source_time_micros: i64,
    recorded_at_micros: i64,
    changes: Vec<ClientContextMark>,
    supersedes: Option<u64>,
}

/// Whether a recorded date (the day the client said it, the question was
/// relayed or a response was checked for) lies past the recording time plus
/// `SOURCE_TIME_LEEWAY_MICROS`.
fn said_after_recording(source_time_micros: i64, recorded_at_micros: i64) -> bool {
    source_time_micros > recorded_at_micros.saturating_add(SOURCE_TIME_LEEWAY_MICROS)
}

/// The shared stages of every statement decision, in order: the date the
/// client said it, the marks (count, repeats, unknown targets, stale
/// versions), the content references, then the next statement number.
fn decide_statement(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
    draft: StatementDraft,
) -> Result<ClientStatementRecorded, ClientRelayError> {
    if said_after_recording(draft.source_time_micros, draft.recorded_at_micros) {
        return Err(ClientRelayError::SaidAfterRecording);
    }
    let changes = context_targets(context, &draft.changes)?;
    if draft.quote.version == 0 || draft.speaker.version == 0 {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let statement = state.next_statement().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientStatementRecorded {
        statement,
        statement_id: draft.statement_id,
        topic_id: draft.topic_id,
        topic_version: facts.version,
        kind: draft.kind,
        quote: draft.quote,
        speaker: draft.speaker,
        channel: draft.channel,
        source_time_micros: draft.source_time_micros,
        recorder: draft.recorder,
        changes,
        supersedes: draft.supersedes,
    })
}

/// Records the client's answer to a kept question: any current topic member
/// may, for any question, and may mark what of `context` the answer changes.
pub fn decide_record_answer(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
    command: RecordClientAnswer,
) -> Result<ClientStatementRecorded, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.recorder) {
        return Err(ClientRelayError::NotMember);
    }
    if state
        .question(command.question)
        .is_none_or(|record| record.posed.topic_id != command.topic_id)
    {
        return Err(ClientRelayError::NoSuchQuestion);
    }
    decide_statement(
        facts,
        state,
        context,
        StatementDraft {
            topic_id: command.topic_id,
            statement_id: command.statement_id,
            recorder: command.recorder,
            kind: ClientStatementKind::Answer {
                question: command.question,
            },
            quote: command.quote,
            speaker: command.speaker,
            channel: command.channel,
            source_time_micros: command.source_time_micros,
            recorded_at_micros: command.recorded_at_micros,
            changes: command.changes,
            supersedes: None,
        },
    )
}

/// Records what the client said on their own: any current topic member may,
/// related or not, and may mark what of `context` the opinion changes. The
/// order is `decide_record_answer`'s without the question check.
pub fn decide_record_opinion(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
    command: RecordClientOpinion,
) -> Result<ClientStatementRecorded, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.recorder) {
        return Err(ClientRelayError::NotMember);
    }
    decide_statement(
        facts,
        state,
        context,
        StatementDraft {
            topic_id: command.topic_id,
            statement_id: command.statement_id,
            recorder: command.recorder,
            kind: ClientStatementKind::Opinion,
            quote: command.quote,
            speaker: command.speaker,
            channel: command.channel,
            source_time_micros: command.source_time_micros,
            recorded_at_micros: command.recorded_at_micros,
            changes: command.changes,
            supersedes: None,
        },
    )
}

/// Allows a correction: the principal is a current topic member, the
/// statement is one of this topic's, and the principal recorded it. A
/// superseded statement may still be corrected. Who recorded a statement
/// never changes, so a command checks this before an idempotent replay.
pub fn authorize_correction<'a>(
    facts: &TopicAccessFacts,
    state: &'a ClientRelayState,
    topic_id: Uuid,
    statement: u64,
    principal: Uuid,
) -> Result<&'a StatementRecord, ClientRelayError> {
    if !is_member(facts, topic_id, principal) {
        return Err(ClientRelayError::NotMember);
    }
    let record = state
        .statement(statement)
        .filter(|record| record.recorded.topic_id == topic_id)
        .ok_or(ClientRelayError::NoSuchStatement)?;
    if record.recorded.recorder != principal {
        return Err(ClientRelayError::NotRecorder);
    }
    Ok(record)
}

/// Corrects a transcription error in one statement as its next wording
/// version. In order: `authorize_correction`, the date the client said it,
/// the wording version on screen against the current one, the content
/// references, then the next version. The kind, the question and the marks
/// stay as recorded.
pub fn decide_correct(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    command: CorrectClientStatement,
) -> Result<ClientStatementCorrected, ClientRelayError> {
    let record = authorize_correction(
        facts,
        state,
        command.topic_id,
        command.statement,
        command.corrected_by,
    )?;
    if said_after_recording(command.source_time_micros, command.recorded_at_micros) {
        return Err(ClientRelayError::SaidAfterRecording);
    }
    if command.version != record.version {
        return Err(ClientRelayError::Conflict);
    }
    if command.quote.version == 0 || command.speaker.version == 0 || command.reason.version == 0 {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let version = record
        .version
        .checked_add(1)
        .ok_or(ClientRelayError::Conflict)?;
    Ok(ClientStatementCorrected {
        statement: command.statement,
        statement_id: record.recorded.statement_id,
        topic_id: command.topic_id,
        topic_version: facts.version,
        version,
        quote: command.quote,
        speaker: command.speaker,
        channel: command.channel,
        source_time_micros: command.source_time_micros,
        reason: command.reason,
        corrected_by: command.corrected_by,
    })
}

/// Records what the client said later instead of one earlier statement: any
/// current topic member may (D4). In order: membership, the superseded
/// statement is one of this topic's, it is not yet superseded, then
/// `decide_record_answer`'s stages. The new statement has the superseded
/// statement's kind (an answer to the same question, or an opinion).
pub fn decide_supersede(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
    command: SupersedeClientStatement,
) -> Result<ClientStatementRecorded, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.recorder) {
        return Err(ClientRelayError::NotMember);
    }
    let earlier = state
        .statement(command.supersedes)
        .filter(|record| record.recorded.topic_id == command.topic_id)
        .ok_or(ClientRelayError::NoSuchStatement)?;
    if earlier.superseded_by.is_some() {
        return Err(ClientRelayError::AlreadySuperseded);
    }
    decide_statement(
        facts,
        state,
        context,
        StatementDraft {
            topic_id: command.topic_id,
            statement_id: command.statement_id,
            recorder: command.recorder,
            kind: earlier.recorded.kind,
            quote: command.quote,
            speaker: command.speaker,
            channel: command.channel,
            source_time_micros: command.source_time_micros,
            recorded_at_micros: command.recorded_at_micros,
            changes: command.changes,
            supersedes: Some(command.supersedes),
        },
    )
}

/// Records that a member relayed a kept question to the client: any current
/// topic member may (D4), for any question, as often as needed, also after
/// an answer is recorded. In order: membership, the question, the relay date
/// against the recording time plus `SOURCE_TIME_LEEWAY_MICROS`, then the
/// next relay number.
pub fn decide_record_relay(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    command: RecordClientQuestionRelayed,
) -> Result<ClientQuestionRelayed, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.relayer) {
        return Err(ClientRelayError::NotMember);
    }
    if state
        .question(command.question)
        .is_none_or(|record| record.posed.topic_id != command.topic_id)
    {
        return Err(ClientRelayError::NoSuchQuestion);
    }
    if said_after_recording(command.relayed_on_micros, command.recorded_at_micros) {
        return Err(ClientRelayError::RelayedAfterRecording);
    }
    let relay = state.next_relay().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientQuestionRelayed {
        relay,
        question: command.question,
        topic_id: command.topic_id,
        topic_version: facts.version,
        channel: command.channel,
        relayed_on_micros: command.relayed_on_micros,
        relayer: command.relayer,
    })
}

/// Records that the client has not responded to a question's latest relay:
/// any current topic member may (D4). In order: membership, the question,
/// the checked date against the recording time plus
/// `SOURCE_TIME_LEEWAY_MICROS`, no recorded answer, a recorded relay, the
/// relay is one of the question's, it is the latest one (else the screen is
/// stale), it has no no response yet, the checked date is not before its
/// relay date, the reason reference, then the next no-response number. The
/// dates are compared here only; a stored status never reads them.
pub fn decide_record_no_response(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    command: RecordClientNoResponse,
) -> Result<ClientNoResponseRecorded, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.recorder) {
        return Err(ClientRelayError::NotMember);
    }
    if state
        .question(command.question)
        .is_none_or(|record| record.posed.topic_id != command.topic_id)
    {
        return Err(ClientRelayError::NoSuchQuestion);
    }
    if said_after_recording(command.checked_on_micros, command.recorded_at_micros) {
        return Err(ClientRelayError::CheckedAfterRecording);
    }
    if state.answers_to(command.question).next().is_some() {
        return Err(ClientRelayError::AlreadyAnswered);
    }
    let latest = state
        .latest_relay(command.question)
        .ok_or(ClientRelayError::NotRelayed)?;
    if state
        .relay(command.relay)
        .is_none_or(|relay| relay.relayed.question != command.question)
    {
        return Err(ClientRelayError::NoSuchRelay);
    }
    if command.relay != latest.relayed.relay {
        return Err(ClientRelayError::Conflict);
    }
    if state.no_response_for(command.relay).is_some() {
        return Err(ClientRelayError::NoResponseAlreadyRecorded);
    }
    if command.checked_on_micros < latest.relayed.relayed_on_micros {
        return Err(ClientRelayError::CheckedBeforeRelay);
    }
    if command.reason.version == 0 {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let no_response = state.next_no_response().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientNoResponseRecorded {
        no_response,
        question: command.question,
        relay: command.relay,
        topic_id: command.topic_id,
        topic_version: facts.version,
        checked_on_micros: command.checked_on_micros,
        reason: command.reason,
        recorder: command.recorder,
    })
}

/// Records that a member relayed the current official result to the client:
/// any current topic member may (D4), the same official version as often as
/// needed. In order: membership, official content, the previewed official
/// version against the current one, the previewed standing against the
/// current one (a stale preview is a conflict), the relay date against the
/// recording time plus `SOURCE_TIME_LEEWAY_MICROS`, the relay date against
/// the day the official version was officialized, then the next result relay
/// number. Everything else comes from `official`.
pub fn decide_record_result_relay(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    official: Option<&CurrentOfficialFacts>,
    command: RecordResultReviewRelay,
) -> Result<ResultReviewRelayed, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.relayer) {
        return Err(ClientRelayError::NotMember);
    }
    let official = official.ok_or(ClientRelayError::NoOfficialContent)?;
    if command.official_version != official.official_version
        || command.standing != official.standing
    {
        return Err(ClientRelayError::Conflict);
    }
    if said_after_recording(command.relayed_on_micros, command.recorded_at_micros) {
        return Err(ClientRelayError::ResultRelayedAfterRecording);
    }
    if command.relayed_on_micros < official.officialized_on_micros {
        return Err(ClientRelayError::RelayedBeforeOfficialization);
    }
    let result_relay = state
        .next_result_relay()
        .ok_or(ClientRelayError::Conflict)?;
    Ok(ResultReviewRelayed {
        result_relay,
        topic_id: command.topic_id,
        topic_version: facts.version,
        official_event_id: official.official_event_id,
        official_version: official.official_version,
        wording_version: official.wording_version,
        official_topic_version: official.official_topic_version,
        standing: official.standing,
        channel: command.channel,
        relayed_on_micros: command.relayed_on_micros,
        relayer: command.relayer,
    })
}

/// Whether what a result relay told the client is still the current
/// official content, from the relay and the current official facts alone
/// (no clock, date, response or execution state): another official version
/// replaced it; else a reconsideration opened since it (one the relay was
/// not already recorded under); else it is current, also when a
/// reconsideration closed with no change needed or the official version is
/// no longer the current agreement.
pub fn result_relay_currency(
    relayed: &ResultReviewRelayed,
    current: &CurrentOfficialFacts,
) -> ResultRelayCurrency {
    if relayed.official_version != current.official_version {
        return ResultRelayCurrency::Replaced {
            current_official_version: current.official_version,
        };
    }
    if let RelayedOfficialStanding::UnderReconsideration {
        reconsideration,
        since_topic_version,
    } = current.standing
    {
        let relayed_under_it = matches!(
            relayed.standing,
            RelayedOfficialStanding::UnderReconsideration { reconsideration: r, .. } if r == reconsideration
        );
        if !relayed_under_it {
            return ResultRelayCurrency::ReconsideredSince {
                reconsideration,
                since_topic_version,
            };
        }
    }
    ResultRelayCurrency::Current
}

/// The change cause a marked review response carries: `None` for an
/// unmarked one. The record-review command, the cause readers and later
/// entries all build the cause here.
pub fn review_context_cause(
    event_id: Uuid,
    recorded: &ClientReviewRecorded,
) -> Option<ChangeCause> {
    recorded.changes.as_ref()?;
    Some(ChangeCause {
        kind: ChangeCauseKind::ClientReviewRecorded,
        target: ChangeTarget::ClientReview {
            id: recorded.review_id,
        },
        event_id,
    })
}

/// Records the client's explicit review response to one result relay: any
/// current topic member may (D4), also for a relay of a past official
/// version (the current official state is not an input). In order:
/// membership; the result relay; the replaced response (one of this relay's,
/// else `NoSuchReview`; the relay's current one, else a stale screen
/// `Conflict`; without one while the relay has a current response, also
/// `Conflict`); a correction by the replaced response's recorder only; the
/// response date against the recording time plus
/// `SOURCE_TIME_LEEWAY_MICROS` and against the relay date; marks only for a
/// response that did not accept or requested changes; the marks (count,
/// repeats, unknown targets, stale versions); the evidence among `evidence`
/// (unknown is `NoSuchEvidence`, another version a `Conflict`); the content
/// references; then the next review number.
pub fn decide_record_review(
    facts: &TopicAccessFacts,
    state: &ClientRelayState,
    context: &ClientContextFacts,
    evidence: &ReviewEvidenceFacts,
    command: RecordClientReview,
) -> Result<ClientReviewRecorded, ClientRelayError> {
    if !is_member(facts, command.topic_id, command.recorder) {
        return Err(ClientRelayError::NotMember);
    }
    let relay = state
        .result_relay(command.result_relay)
        .filter(|relay| relay.relayed.topic_id == command.topic_id)
        .ok_or(ClientRelayError::NoSuchResultRelay)?;
    let current = state
        .current_review_of(command.result_relay)
        .map(|current| current.recorded.review);
    match &command.replaces {
        Some(replaces) => {
            let replaced = state
                .review(replaces.review())
                .filter(|replaced| replaced.recorded.result_relay == command.result_relay)
                .ok_or(ClientRelayError::NoSuchReview)?;
            if current != Some(replaced.recorded.review) {
                return Err(ClientRelayError::Conflict);
            }
            if matches!(replaces, ClientReviewReplaces::Correction { .. })
                && replaced.recorded.recorder != command.recorder
            {
                return Err(ClientRelayError::NotTheReviewRecorder);
            }
        }
        None if current.is_some() => return Err(ClientRelayError::Conflict),
        None => {}
    }
    if said_after_recording(command.source_time_micros, command.recorded_at_micros) {
        return Err(ClientRelayError::SaidAfterRecording);
    }
    if command.source_time_micros < relay.relayed.relayed_on_micros {
        return Err(ClientRelayError::ReviewSaidBeforeRelay);
    }
    if !command.changes.is_empty() && command.outcome.is_acceptance() {
        return Err(ClientRelayError::ContextMarksNotAllowed);
    }
    let changes = context_targets(context, &command.changes)?;
    if let Some(cited) = &command.evidence {
        let current_version = evidence
            .citable
            .iter()
            .find(|(material_id, _)| *material_id == cited.material_id)
            .map(|(_, version)| *version)
            .ok_or(ClientRelayError::NoSuchEvidence)?;
        if cited.version != current_version {
            return Err(ClientRelayError::Conflict);
        }
    }
    let conditions_valid = match &command.outcome {
        ClientReviewOutcome::ConditionallyAccepted { conditions } => conditions.version != 0,
        ClientReviewOutcome::Accepted
        | ClientReviewOutcome::NotAccepted
        | ClientReviewOutcome::ChangeRequested => true,
    };
    let reason_valid = match &command.replaces {
        Some(ClientReviewReplaces::Correction { reason, .. }) => reason.version != 0,
        Some(ClientReviewReplaces::LaterResponse { .. }) | None => true,
    };
    if command.quote.version == 0
        || command.speaker.version == 0
        || !conditions_valid
        || !reason_valid
    {
        return Err(ClientRelayError::InvalidContentReference);
    }
    let review = state.next_review().ok_or(ClientRelayError::Conflict)?;
    Ok(ClientReviewRecorded {
        review,
        review_id: command.review_id,
        topic_id: command.topic_id,
        topic_version: facts.version,
        result_relay: command.result_relay,
        official_version: relay.relayed.official_version,
        outcome: command.outcome,
        quote: command.quote,
        speaker: command.speaker,
        channel: command.channel,
        source_time_micros: command.source_time_micros,
        evidence: command.evidence,
        replaces: command.replaces,
        changes,
        recorder: command.recorder,
    })
}

/// Resolves the statement numbers a claim cites into this topic's statements,
/// from one relay state of `topic_id`. In order: at most
/// `MAX_CITED_STATEMENTS`, each number at most once, every number a statement
/// of this topic at a positive version (an unknown number, another topic's
/// statement and version 0 are one refusal), then every version the
/// statement's current one. The citations come back in statement-number
/// order, so the same choice in any order cites the same way.
pub fn cite_statements(
    state: &ClientRelayState,
    topic_id: Uuid,
    cites: &[StatementCite],
) -> Result<Vec<ClientStatementCitation>, ClientRelayError> {
    if cites.len() > MAX_CITED_STATEMENTS {
        return Err(ClientRelayError::TooManyCitedStatements);
    }
    for (index, cite) in cites.iter().enumerate() {
        if cites[..index]
            .iter()
            .any(|seen| seen.statement == cite.statement)
        {
            return Err(ClientRelayError::DuplicateCitedStatement);
        }
    }
    let mut cited = Vec::with_capacity(cites.len());
    for cite in cites {
        let record = state
            .statement(cite.statement)
            .filter(|record| cite.version != 0 && record.recorded.topic_id == topic_id)
            .ok_or(ClientRelayError::NoSuchClientStatement)?;
        cited.push((cite.statement, cite.version, record));
    }
    if cited
        .iter()
        .any(|(_, version, record)| *version != record.version)
    {
        return Err(ClientRelayError::Conflict);
    }
    cited.sort_unstable_by_key(|(statement, _, _)| *statement);
    Ok(cited
        .into_iter()
        .map(|(_, version, record)| ClientStatementCitation {
            statement_id: record.recorded.statement_id,
            version,
        })
        .collect())
}
