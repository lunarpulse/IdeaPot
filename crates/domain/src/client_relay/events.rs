// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT

use crate::claim::MaterialCitation;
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
