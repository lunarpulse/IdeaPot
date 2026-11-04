// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-11 client relay: the questions the team keeps for the client and the
//! client's answers, recorded verbatim by topic members.
//!
//! Every current topic member reads the same records; there is no per-viewer
//! field. The only identifiers are the request's `command_id` and `topic_id`;
//! questions and statements are addressed by their per-topic numbers and
//! members appear as handles (former members as `a former member`). The
//! client's speaker is display text, never an account. Optional fields always
//! serialize (as `null`) so the key set of every type is fixed.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// How the client said it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientChannelWire {
    Meeting,
    Call,
    Email,
    Message,
    Other,
}

/// Whether any client answer is recorded for a question. No answer recorded
/// is never an answer, an agreement or an acceptance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ClientQuestionStatusWire {
    NoAnswerRecorded,
    AnswerRecorded,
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
}

/// Result of a client relay command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClientRelayResultWire {
    pub question: u64,
    /// The recorded statement's number; `null` for a kept question.
    pub statement: Option<u64>,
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
    /// `answer_recorded` exactly when `answers` is not empty.
    pub status: ClientQuestionStatusWire,
    /// Ascending statement number.
    pub answers: Vec<ClientAnswerWire>,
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
}
