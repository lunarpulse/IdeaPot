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
pub struct TopicUnderstandingWire {
    pub schema_version: u32,
    pub topic_id: Uuid,
    pub topic_version: u64,
    pub read_at_micros: i64,
    pub key_questions: Vec<KeyQuestionWire>,
    pub my_checks: Vec<AlignmentCheckWire>,
    pub my_stances: Vec<StanceWire>,
    pub shared_stances: Vec<StanceWire>,
}
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyQuestionWire {
    pub question_id: Uuid,
    pub question: String,
    pub posed_by: String,
    pub posed_at_micros: i64,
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
