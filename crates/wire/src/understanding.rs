// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Authorized S-07 records; private record metadata never crosses this boundary.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UnderstandingCommandWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub action: UnderstandingActionWire,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum UnderstandingActionWire {
    PoseKeyQuestion {
        question: String,
    },
    RecordAlignment {
        topic_version: u64,
        answers: Vec<KeyQuestionAnswerInputWire>,
        reason: String,
        /// Present only when the member has a current private key-question
        /// set; absent keeps the request and its digest as before.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        personal: Option<PersonalAnswersInputWire>,
    },
    RecordStance {
        topic_version: u64,
        position: String,
        reason: String,
        audience: String,
    },
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyQuestionAnswerInputWire {
    pub question_id: Uuid,
    pub answer: String,
    pub meaning_unclear: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalAnswersInputWire {
    pub set_id: Uuid,
    pub answers: Vec<PersonalAnswerInputWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalAnswerInputWire {
    pub question_id: Uuid,
    /// An empty string means no answer.
    pub answer: String,
    pub marks: Vec<MisunderstandingMarkWire>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MisunderstandingMarkWire {
    Unmarked,
    Understood,
    Disagree,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TopicUnderstandingWire {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub read_at_micros: i64,
    pub key_questions: Vec<KeyQuestionWire>,
    pub my_checks: Vec<AlignmentCheckWire>,
    pub my_stances: Vec<StanceWire>,
    pub shared_stances: Vec<StanceWire>,
    /// The viewer's own most recent private key-question set; absent when the
    /// viewer has none, so other members' sets leave no trace.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub my_key_questions: Option<PersonalKeyQuestionSetWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyQuestionWire {
    pub question_id: Uuid,
    pub question: String,
    pub posed_by: String,
    pub posed_at_micros: i64,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalKeyQuestionSetWire {
    pub set_id: Uuid,
    pub topic_version: u64,
    pub status: PersonalSetStatusWire,
    /// 1-based number of the breadth and depth check the set came from.
    pub source_check: u32,
    pub adopted_at_micros: i64,
    /// The viewer's latest understanding check at the current topic version
    /// recorded this set's questions.
    pub included_in_latest_check: bool,
    /// Filled only while the set is current.
    pub questions: Vec<PersonalKeyQuestionWire>,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PersonalSetStatusWire {
    Current,
    Superseded,
    Stale,
    Revoked,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalKeyQuestionWire {
    pub question_id: Uuid,
    pub question: String,
    pub edited: bool,
    pub misunderstandings: Vec<String>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalKeyQuestionAnswerWire {
    /// `None` once the set's source was revoked.
    pub question: Option<String>,
    pub answer: Option<String>,
    pub marks: Vec<PersonalMarkWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PersonalMarkWire {
    pub misunderstanding: String,
    pub mark: MisunderstandingMarkWire,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlignmentCheckWire {
    pub alignment_id: Uuid,
    pub topic_version: u64,
    pub answers: Vec<KeyQuestionAnswerWire>,
    pub reason: String,
    pub outcome: String,
    pub recorded_at_micros: i64,
    pub invalidation: Option<AlignmentInvalidationWire>,
    #[serde(default)]
    pub context_changed: bool,
    /// Authorized, ordered reasons for invalidation; empty preserves legacy presentation.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub invalidation_reasons: Vec<String>,
    /// The member's private answers and marks; empty when the check had no
    /// private key-question set.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub personal_answers: Vec<PersonalKeyQuestionAnswerWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlignmentInvalidationWire {
    pub topic_version: u64,
    pub material_id: Uuid,
    pub material_title: String,
    pub previous_version: u64,
    pub version: u64,
    pub reason: String,
    #[serde(default)]
    pub cause: Option<crate::workbench::ChangeCauseWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyQuestionAnswerWire {
    pub question_id: Uuid,
    pub question: String,
    pub answer: Option<String>,
    pub meaning_unclear: bool,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StanceWire {
    pub stance_id: Uuid,
    pub member: String,
    pub topic_version: u64,
    pub position: String,
    pub reason: String,
    pub audience: String,
    pub recorded_at_micros: i64,
}
