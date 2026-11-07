// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-11 client relay: the questions the team keeps for the client, the
//! client's answers and opinions, recorded verbatim by topic members, and
//! under each statement the team's interpretations (claims citing it).
//!
//! Every current topic member reads the same records; there is no per-viewer
//! field. The only identifiers are the request's `command_id` and `topic_id`,
//! the `claim_id`/`invariant_id` of the records a statement may mark, which
//! every member already reads on S-02 and S-08, and the `claim_id` of an
//! interpretation, also an S-02 claim; questions, statements, relays and no
//! responses are addressed by their per-topic numbers and members appear as
//! handles (former members as `a former member`). The client's speaker is
//! display text, never an account. Optional fields always serialize (as
//! `null`) so the key set of every type is fixed; only the context-change
//! additions (`changes`, `context_topic_version`, `context_change`,
//! `context_targets`), the opinion and interpretation additions (`opinions`,
//! `interpretations`), the correction and supersession additions
//! (`corrections`, `superseded_by`, `supersedes`, `cited_version`) and the
//! relay and no-response additions (`relays`, `no_responses`) and the result
//! review additions (`official`, `result_relays`) and the client review
//! additions (`reviews`, `latest_client_review`,
//! `review_evidence_candidates`, a review request's `changes`, a review
//! result's `context_topic_version`) are omitted when absent or empty, so a
//! relay without them keeps its earlier bytes. No field reads elapsed time,
//! a deadline or whether anything was read; no result relay carries the
//! relayed official record's event id. A client review response carries no
//! entity id: only an evidence candidate names its material by the
//! `material_id` every member already reads on S-02, and only for a
//! material every topic member can see.
use crate::agreement::{OfficialAgreementStateWire, OfficialClientRelayWire};
use crate::workbench::MaterialCitationWire;
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// Whether `text` holds a control character the relay refuses before any
/// trimming; a multi-line field (`multiline`) may hold line feeds. Shared by the
/// browser's pre-check and the application so both reject the same raw input.
pub fn client_text_has_controls(text: &str, multiline: bool) -> bool {
    text.chars()
        .any(|character| character.is_control() && !(multiline && character == '\n'))
}

/// How the client said it, or how a question was relayed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientChannelWire {
    Meeting,
    Call,
    Email,
    Message,
    Other,
}

/// Where a kept question stands, from the relay records alone. Every status
/// but `answer_recorded` is "unconfirmed by client"; no answer recorded, a
/// relay and a recorded no response are never an answer, an agreement or an
/// acceptance, and an answer recorded is not one either.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientQuestionStatusWire {
    /// Kept: no client answer and no relay recorded.
    NoAnswerRecorded,
    /// No client answer; the latest relay has no recorded no response.
    Relayed,
    /// No client answer; the latest relay has a recorded no response.
    NoResponseRecorded,
    AnswerRecorded,
}

/// What a client statement is: an answer to a kept question or an opinion
/// the client volunteered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientStatementKindWire {
    Answer,
    Opinion,
}

/// Request to keep a question the team wants to confirm with the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PoseClientQuestionWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub question: String,
}

/// Request to record the client's answer to a kept question.
/// `source_time_micros` is UTC midnight of the day the client said it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordClientAnswerWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub question: u64,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannelWire,
    pub source_time_micros: i64,
    /// What the client's words change, in the order marked; omitted when
    /// nothing is marked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<ClientContextMarkWire>,
}

/// Request to record what the client said on their own, not as an answer to
/// a kept question. `source_time_micros` is UTC midnight of the day the
/// client said it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordClientOpinionWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannelWire,
    pub source_time_micros: i64,
    /// What the client's words change, in the order marked; omitted when
    /// nothing is marked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<ClientContextMarkWire>,
}

/// One existing record an answer is marked as changing, at the version shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientContextMarkWire {
    Claim { claim_id: Uuid, version: u64 },
    Invariant { invariant_id: Uuid, version: u64 },
    Decision { wording_version: u64 },
}

/// Request to correct a transcription error in a recorded client statement:
/// its whole new wording at the wording version on screen, and why. Only
/// the member who recorded the statement can correct it.
/// `source_time_micros` is UTC midnight of the day the client said it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct CorrectClientStatementWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub statement: u64,
    /// The wording version on screen.
    pub version: u64,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannelWire,
    pub source_time_micros: i64,
    pub reason: String,
}

/// Request to record what the client said later instead of an earlier
/// statement: a new statement of the same kind (an answer to the same
/// question, or an opinion) that supersedes it.
/// `source_time_micros` is UTC midnight of the day the client said it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SupersedeClientStatementWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    /// The number of the statement the new one supersedes.
    pub supersedes: u64,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannelWire,
    pub source_time_micros: i64,
    /// What the client's words change, in the order marked; omitted when
    /// nothing is marked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<ClientContextMarkWire>,
}

/// Request to record that the signed-in member relayed a kept question to
/// the client. `relayed_on_micros` is UTC midnight of the day it was relayed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordClientQuestionRelayedWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub question: u64,
    pub channel: ClientChannelWire,
    pub relayed_on_micros: i64,
}

/// Request to record that the client has not responded to the latest relay
/// of a question (`relay`, the one on screen), with why.
/// `checked_on_micros` is UTC midnight of the day the member checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordClientNoResponseWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub question: u64,
    pub relay: u64,
    pub checked_on_micros: i64,
    pub reason: String,
}

/// Request to record that the signed-in member relayed the current official
/// result to the client, against the official version and its agreement
/// state (`null` while it is the current agreement) the relay preview
/// showed. `relayed_on_micros` is UTC midnight of the day it was relayed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordResultReviewRelayWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub official_version: u64,
    pub agreement: Option<OfficialAgreementStateWire>,
    pub channel: ClientChannelWire,
    pub relayed_on_micros: i64,
}

/// What the client said about a relayed official version. There is no
/// default: a response is recorded only when the client said it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientReviewOutcomeWire {
    Accepted,
    ConditionallyAccepted,
    NotAccepted,
    ChangeRequested,
}

/// How a new response replaces the relay's current response on screen: the
/// client's later response, or the recorder's correction with why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case", deny_unknown_fields)]
pub enum ClientReviewReplacesRequestWire {
    LaterResponse { review: u64 },
    Correction { review: u64, reason: String },
}

/// Request to record the client's explicit review response to one result
/// relay. `conditions` only for an acceptance with conditions; `evidence`
/// one material every topic member can see, at its current version;
/// `replaces` the relay's current response when there is one.
/// `source_time_micros` is UTC midnight of the day the client responded.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RecordClientReviewWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub result_relay: u64,
    pub outcome: ClientReviewOutcomeWire,
    pub conditions: Option<String>,
    pub quote: String,
    pub speaker: String,
    pub channel: ClientChannelWire,
    pub source_time_micros: i64,
    pub evidence: Option<MaterialCitationWire>,
    pub replaces: Option<ClientReviewReplacesRequestWire>,
    /// What a non-acceptance or change request changes, in the order
    /// marked; omitted when nothing is marked.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<ClientContextMarkWire>,
}

/// Result of a client relay command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientRelayResultWire {
    pub question: u64,
    /// The recorded statement's number; `null` for a kept question.
    pub statement: Option<u64>,
    pub cursor: String,
    /// The topic version a marked answer advanced the context to; omitted
    /// for a kept question and an unmarked answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
}

/// Result of recording a client opinion.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientOpinionResultWire {
    /// The recorded statement's number.
    pub statement: u64,
    pub cursor: String,
    /// The topic version a marked opinion advanced the context to; omitted
    /// for an unmarked opinion.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
}

/// Result of correcting a client statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientCorrectionResultWire {
    pub statement: u64,
    /// The new wording version.
    pub version: u64,
    pub cursor: String,
    /// The topic version the correction advanced the context to; omitted
    /// when the statement neither changed the context nor is cited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
}

/// Result of recording what the client said later.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientSupersessionResultWire {
    /// The new statement's number.
    pub statement: u64,
    /// The number of the statement it supersedes.
    pub supersedes: u64,
    pub cursor: String,
    /// The topic version the new statement advanced the context to; omitted
    /// when nothing was marked and the superseded statement neither changed
    /// the context nor is cited.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
}

/// Result of recording a relay of a question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientQuestionRelayedResultWire {
    pub question: u64,
    /// The recorded relay's number.
    pub relay: u64,
    pub cursor: String,
}

/// Result of recording a no response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientNoResponseResultWire {
    pub question: u64,
    /// The recorded no response's number.
    pub no_response: u64,
    pub cursor: String,
}

/// Result of recording a result relay.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultReviewRelayResultWire {
    /// The recorded result relay's number.
    pub result_relay: u64,
    /// The relayed official version.
    pub official_version: u64,
    pub cursor: String,
}

/// Whether what a result relay told the client is still the current
/// official content: `current`, under a reconsideration opened since the
/// relay, or replaced by a later official version. Never a client response.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResultRelayCurrencyWire {
    Current,
    ReconsideredSince {
        reconsideration: u64,
        since_topic_version: u64,
    },
    Replaced {
        current_official_version: u64,
    },
}

/// Result of recording a client review response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientReviewResultWire {
    /// The recorded response's number.
    pub review: u64,
    pub result_relay: u64,
    /// The relay's official version, the only one the response is about.
    pub official_version: u64,
    /// The topic version a marked response advanced the context to; omitted
    /// for an unmarked response.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
    pub cursor: String,
}

/// The S-11 client relay screen.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientRelayWire {
    pub schema_version: u16,
    pub topic_version: u64,
    pub read_at_micros: i64,
    /// Newest first (descending question number).
    pub questions: Vec<ClientQuestionWire>,
    /// What an answer may mark; omitted when the topic has none.
    #[serde(default, skip_serializing_if = "ClientContextCandidatesWire::is_empty")]
    pub context_targets: ClientContextCandidatesWire,
    /// Newest first (descending statement number); omitted when there are
    /// none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub opinions: Vec<ClientOpinionWire>,
    /// What a result relay would relay now; omitted when the topic has no
    /// official content.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub official: Option<ClientRelayOfficialWire>,
    /// Newest first (descending result relay number); omitted when there are
    /// none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub result_relays: Vec<ResultRelayWire>,
    /// The client review status of the current official version; omitted
    /// when no client response is recorded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub latest_client_review: Option<LatestClientReviewWire>,
    /// The materials a response may cite as evidence: every topic-members
    /// material of this topic at its current version, in material id order;
    /// omitted without a result relay or such a material.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub review_evidence_candidates: Vec<ClientReviewEvidenceCandidateWire>,
}

/// The current official version as a result relay preview shows it: its
/// wording, conditions, uncertainty, versions and agreement state (`null`
/// while it is the current agreement). No handle, position, premise or
/// execution fact.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientRelayOfficialWire {
    pub official_version: u64,
    pub wording_version: u64,
    /// The topic version the official record was agreed at.
    pub topic_version: u64,
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
    pub agreement: Option<OfficialAgreementStateWire>,
    pub officialized_at_micros: i64,
}

/// One recorded result relay: the relayed official version's content and
/// versions, its agreement state when relayed (`null` for the current
/// agreement), its currency now, how and on which day. Not a client response
/// or acceptance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResultRelayWire {
    pub result_relay: u64,
    pub official_version: u64,
    pub wording_version: u64,
    /// The topic version the relayed official record was agreed at.
    pub official_topic_version: u64,
    pub agreement: Option<OfficialAgreementStateWire>,
    pub currency: ResultRelayCurrencyWire,
    pub wording: String,
    pub conditions: Option<String>,
    pub uncertainty: Option<String>,
    pub channel: ClientChannelWire,
    /// UTC midnight of the day the result was relayed.
    pub relayed_on_micros: i64,
    /// The relaying member's handle.
    pub relayer: String,
    /// The topic version the relay was recorded at.
    pub topic_version: u64,
    pub recorded_at_micros: i64,
    /// The client's recorded responses to this relay, ascending review
    /// number; omitted when none is recorded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviews: Vec<ClientReviewWire>,
}

/// One recorded client review response to a result relay, in the client's
/// words: about the relay's official version only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientReviewWire {
    pub review: u64,
    pub outcome: ClientReviewOutcomeWire,
    /// The conditions the client stated; only for an acceptance with
    /// conditions.
    pub conditions: Option<String>,
    /// The client's words, verbatim.
    pub quote: String,
    /// Who said it on the client side (display text).
    pub speaker: String,
    pub channel: ClientChannelWire,
    /// UTC midnight of the day the client responded.
    pub source_time_micros: i64,
    /// The recorder's handle.
    pub recorder: String,
    /// The topic version the response was recorded at.
    pub topic_version: u64,
    pub recorded_at_micros: i64,
    pub evidence: Option<ClientReviewEvidenceWire>,
    /// The earlier response this one replaces.
    pub replaces: Option<ClientReviewReplacesWire>,
    /// The later response that replaced this one; `null` while current.
    pub replaced_by: Option<ClientReviewReplacedByWire>,
    /// What a marked non-acceptance or change request changed.
    pub context_change: Option<ClientContextChangeWire>,
}

/// A response's cited material: its title and cited version, its current
/// version and whether it is still available (not withdrawn or lost). No id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientReviewEvidenceWire {
    pub title: String,
    pub version: u64,
    pub current_version: u64,
    pub available: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientReviewReplacementKindWire {
    /// The client responded again.
    LaterResponse,
    /// The recorder corrected the record.
    Correction,
}

/// The response a response replaces, how, and for a correction why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientReviewReplacesWire {
    pub review: u64,
    pub kind: ClientReviewReplacementKindWire,
    pub reason: Option<String>,
}

/// The response that replaced a response, and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientReviewReplacedByWire {
    pub review: u64,
    pub kind: ClientReviewReplacementKindWire,
}

/// The client review status of the current official version: the response,
/// the relay and official version it binds to, its outcome and day, and the
/// relay's currency. Never inferred from silence, agreement or
/// officialization.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LatestClientReviewWire {
    pub review: u64,
    pub result_relay: u64,
    pub official_version: u64,
    pub outcome: ClientReviewOutcomeWire,
    pub source_time_micros: i64,
    pub currency: ResultRelayCurrencyWire,
}

/// The S-02 client relay summary: how many questions are kept, how many of
/// them the client has not confirmed (no answer recorded) and how many have
/// a recorded no response (a subset of the unconfirmed; never an answer, an
/// agreement or an acceptance), how many client statements are current (not
/// superseded; answers and opinions, a correction being the same
/// statement), and the client review status of the current official
/// version. Counted from the relay records alone, the same for every current
/// member: no per-viewer field, name, body, deadline or elapsed time, and no
/// id. Every key always serializes (`official` as `null` without official
/// content).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientRelaySummaryWire {
    pub schema_version: u16,
    pub topic_version: u64,
    pub read_at_micros: i64,
    pub questions: u64,
    pub unconfirmed_questions: u64,
    pub no_response_questions: u64,
    pub statements: u64,
    pub official: Option<ClientRelaySummaryOfficialWire>,
}

/// The client review status of the current official version as the S-02
/// official view shows it: the latest result relay and the client review
/// response for the current official version, each `null` when none is
/// recorded. Never inferred from silence, agreement or officialization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientRelaySummaryOfficialWire {
    pub official_version: u64,
    pub latest_client_relay: Option<OfficialClientRelayWire>,
    pub latest_client_review: Option<LatestClientReviewWire>,
}

/// A material a review response may cite: every topic member can see it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientReviewEvidenceCandidateWire {
    pub material_id: Uuid,
    /// Its current version.
    pub version: u64,
    pub title: String,
}

/// The records of this topic an answer may mark as changed, the same for
/// every current member: claims in record order, invariants in proposal
/// order, the current decision wording.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientContextCandidatesWire {
    pub claims: Vec<ClientClaimCandidateWire>,
    pub invariants: Vec<ClientInvariantCandidateWire>,
    pub decision: Option<ClientDecisionCandidateWire>,
}

impl ClientContextCandidatesWire {
    pub fn is_empty(&self) -> bool {
        self.claims.is_empty() && self.invariants.is_empty() && self.decision.is_none()
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientClaimCandidateWire {
    pub claim_id: Uuid,
    /// The claim's current version (S-02 `ClaimWire.version`).
    pub version: u64,
    /// An excerpt of the claim body.
    pub text: String,
    /// The claim's current epistemic state label.
    pub state: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientInvariantCandidateWire {
    pub invariant_id: Uuid,
    pub version: u64,
    /// An excerpt of the current invariant statement.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientDecisionCandidateWire {
    pub wording_version: u64,
    /// An excerpt of the current decision wording.
    pub text: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientContextTargetKindWire {
    Claim,
    Invariant,
    Decision,
}

/// One record a statement was marked as changing, at the marked version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientContextTargetWire {
    pub kind: ClientContextTargetKindWire,
    pub version: u64,
    /// An excerpt of that version's text.
    pub text: String,
}

/// What a marked statement changed: the topic version its cause advanced the
/// context to and the marked records.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientContextChangeWire {
    pub topic_version: u64,
    /// Claims in record order, then invariants, then the decision.
    pub targets: Vec<ClientContextTargetWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientQuestionWire {
    pub question: u64,
    pub text: String,
    /// The author's handle.
    pub author: String,
    /// The topic version the question was kept at.
    pub topic_version: u64,
    pub posed_at_micros: i64,
    /// From the relay records alone: `answer_recorded` exactly when `answers`
    /// is not empty, else by the latest relay and its no response.
    pub status: ClientQuestionStatusWire,
    /// Ascending statement number.
    pub answers: Vec<ClientAnswerWire>,
    /// Ascending relay number; omitted when the question was never relayed.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub relays: Vec<ClientQuestionRelayWire>,
    /// Ascending no-response number; omitted when none is recorded.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub no_responses: Vec<ClientNoResponseWire>,
}

/// One recorded relay of a question to the client.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientQuestionRelayWire {
    pub relay: u64,
    pub channel: ClientChannelWire,
    /// UTC midnight of the day the question was relayed.
    pub relayed_on_micros: i64,
    /// The relaying member's handle.
    pub relayer: String,
    /// The topic version the relay was recorded at.
    pub topic_version: u64,
    pub recorded_at_micros: i64,
}

/// One recorded no response: not an answer, an agreement or an acceptance.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientNoResponseWire {
    pub no_response: u64,
    /// The relay this no response is about.
    pub relay: u64,
    /// UTC midnight of the day the member checked for a response.
    pub checked_on_micros: i64,
    pub reason: String,
    /// The recording member's handle.
    pub recorder: String,
    /// The topic version the no response was recorded at.
    pub topic_version: u64,
    pub recorded_at_micros: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientAnswerWire {
    pub statement: u64,
    /// The client's words, verbatim.
    pub quote: String,
    /// Who said it on the client side (display text).
    pub speaker: String,
    pub channel: ClientChannelWire,
    /// UTC midnight of the day the client said it.
    pub source_time_micros: i64,
    /// The recorder's handle.
    pub recorder: String,
    /// The topic version the answer was recorded at.
    pub topic_version: u64,
    pub recorded_at_micros: i64,
    /// Omitted when the statement is not marked as changing the context.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_change: Option<ClientContextChangeWire>,
    /// The claims that currently cite this statement, in claim record order;
    /// omitted when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interpretations: Vec<ClientInterpretationWire>,
    /// The corrections of a transcription error, ascending wording version;
    /// the source fields above are the current wording. Omitted when the
    /// statement was never corrected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<ClientCorrectionWire>,
    /// The statement that records what the client said later instead;
    /// omitted while this one is current.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<u64>,
    /// The earlier statement this one supersedes; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<ClientSupersedesWire>,
}

impl ClientAnswerWire {
    /// The current wording version: 1 as recorded, then the last correction's.
    pub fn version(&self) -> u64 {
        wording_version(&self.corrections)
    }
}

/// A client opinion: the same source fields as an answer, without a
/// question.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientOpinionWire {
    pub statement: u64,
    /// The client's words, verbatim.
    pub quote: String,
    /// Who said it on the client side (display text).
    pub speaker: String,
    pub channel: ClientChannelWire,
    /// UTC midnight of the day the client said it.
    pub source_time_micros: i64,
    /// The recorder's handle.
    pub recorder: String,
    /// The topic version the opinion was recorded at.
    pub topic_version: u64,
    pub recorded_at_micros: i64,
    /// Omitted when the statement is not marked as changing the context.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_change: Option<ClientContextChangeWire>,
    /// The claims that currently cite this statement, in claim record order;
    /// omitted when there are none.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub interpretations: Vec<ClientInterpretationWire>,
    /// The corrections of a transcription error, ascending wording version;
    /// the source fields above are the current wording. Omitted when the
    /// statement was never corrected.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub corrections: Vec<ClientCorrectionWire>,
    /// The statement that records what the client said later instead;
    /// omitted while this one is current.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub superseded_by: Option<u64>,
    /// The earlier statement this one supersedes; omitted otherwise.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub supersedes: Option<ClientSupersedesWire>,
}

impl ClientOpinionWire {
    /// The current wording version: 1 as recorded, then the last correction's.
    pub fn version(&self) -> u64 {
        wording_version(&self.corrections)
    }
}

fn wording_version(corrections: &[ClientCorrectionWire]) -> u64 {
    corrections
        .last()
        .map_or(1, |correction| correction.version)
}

/// One wording of a client statement: the client's words, who said it, the
/// channel and the day, at one wording version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientWordingWire {
    pub version: u64,
    /// The client's words, verbatim.
    pub quote: String,
    /// Who said it on the client side (display text).
    pub speaker: String,
    pub channel: ClientChannelWire,
    /// UTC midnight of the day the client said it.
    pub source_time_micros: i64,
}

/// One correction of a transcription error: the wording version it made
/// current, why, by whom and when, and the wording it replaced.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientCorrectionWire {
    pub version: u64,
    pub reason: String,
    /// The corrector's handle.
    pub corrected_by: String,
    pub corrected_at_micros: i64,
    /// The topic version the correction advanced the context to; omitted
    /// when it did not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
    /// The wording this correction replaced (version `version - 1`).
    pub previous: ClientWordingWire,
}

/// The earlier statement a statement supersedes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientSupersedesWire {
    pub statement: u64,
    /// The topic version recording the later statement advanced the context
    /// to; omitted when it did not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub context_topic_version: Option<u64>,
}

/// A team interpretation of a client statement: an S-02 claim that currently
/// cites it, written by the team and never a client statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientInterpretationWire {
    pub claim_id: Uuid,
    /// The claim's current version (S-02 `ClaimWire.version`).
    pub version: u64,
    /// The claim body.
    pub text: String,
    /// The claim's current epistemic state label.
    pub state: String,
    /// The claim author's handle.
    pub author: String,
    /// The wording version the claim cites; omitted when it cites the
    /// current wording.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cited_version: Option<u64>,
}
