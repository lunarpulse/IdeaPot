// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-02 execution records and joint judgments, separate from agreement and
//! official content. The only identifiers are the request's `command_id` and
//! `topic_id`; executions are addressed by their per-topic number.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

/// Whether an execution can be reversed. Unclassified is treated as irreversible.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReversibilityWire {
    Reversible,
    Irreversible,
    Unclassified,
}

/// A judge's judgment on an execution.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionJudgmentWire {
    Maintain,
    Restrict,
    Stop,
    Resume,
}

/// The execution's operating state, changed only by a judgment that holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStateWire {
    NotJudged,
    Maintained,
    Restricted,
    Stopped,
    Resumed,
    /// Halted pending a joint judgment after a reconsideration opened.
    Halted,
}

/// What a judgment request did to an execution, fixed by its reversibility.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum JudgmentRequestEffectWire {
    /// Treated as irreversible: progress and completion are refused.
    Halted,
    /// Reversible: it may continue, but needs a joint judgment.
    JudgmentNeeded,
}

/// The execution's open judgment request after a reconsideration of its
/// official version opened, by number only. Every key always serializes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionJudgmentRequestWire {
    pub reconsideration: u64,
    pub official_version: u64,
    pub effect: JudgmentRequestEffectWire,
    /// The topic version of the commit that requested the judgment.
    pub topic_version: u64,
    pub requested_at_micros: i64,
    /// False once the reconsideration closed; the request stays open until a judgment holds.
    pub reconsideration_open: bool,
}

/// Whether anyone stated a judgment in the current round.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundStatusWire {
    NotStated,
    Pending,
}

/// Why the current round's judgment does not hold, recomputed from current facts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingReasonWire {
    OwnerNotMember,
    TooFewJudges,
    Differ,
    Missing,
    JudgesChanged,
}

/// Request to register an execution linked to the current official version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RegisterExecutionWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub official_version: u64,
    pub name: String,
    pub description: String,
    /// Handle of a current related member.
    pub assignee: String,
    pub reversibility: ReversibilityWire,
}

/// Request to record progress on, or the completion of, an execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RecordExecutionProgressWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub number: u64,
    pub version: u64,
    pub note: String,
    pub completes: bool,
}

/// Request to state one judge's judgment on an execution.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StateExecutionJudgmentWire {
    pub command_id: Uuid,
    pub topic_id: Uuid,
    pub number: u64,
    pub version: u64,
    pub judgment: ExecutionJudgmentWire,
    pub reason: String,
    pub conditions: Option<String>,
    pub review_condition: String,
}

/// Result of an execution command.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionResultWire {
    pub number: u64,
    /// The execution's version after the commit.
    pub version: u64,
    /// The judgment that now holds, when this statement completed it.
    pub held: Option<ExecutionJudgmentWire>,
    pub cursor: String,
}

/// S-02 "Executions": every current topic member reads the same records; only
/// the viewer flags differ.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionsWire {
    pub schema_version: u32,
    pub topic_version: u64,
    pub read_at_micros: i64,
    pub current_official_version: Option<u64>,
    pub viewer_may_register: bool,
    /// Current related members' handles, ascending; filled only when the viewer may register.
    pub assignable: Vec<String>,
    /// Ascending by number.
    pub executions: Vec<ExecutionWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionWire {
    pub number: u64,
    pub version: u64,
    pub name: String,
    pub description: String,
    pub assignee: String,
    pub registered_by: String,
    pub registered_at_micros: i64,
    pub official_version: u64,
    pub reversibility: ReversibilityWire,
    pub treated_as_irreversible: bool,
    pub state: ExecutionStateWire,
    pub completed: bool,
    /// Ledger order.
    pub progress: Vec<ExecutionProgressWire>,
    pub round: u64,
    pub round_status: RoundStatusWire,
    pub pending_reason: Option<PendingReasonWire>,
    /// The topic owner first, then the other judges by handle.
    pub judges: Vec<RequiredJudgeWire>,
    /// Newest first.
    pub held: Vec<HeldJudgmentWire>,
    pub viewer_may_record_progress: bool,
    pub allowed_judgments: Vec<ExecutionJudgmentWire>,
    /// Present only while a judgment request is open on an incomplete
    /// execution; omitted otherwise so earlier reads keep their key set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judgment_request: Option<ExecutionJudgmentRequestWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ExecutionProgressWire {
    pub note: String,
    pub recorded_by: String,
    pub recorded_at_micros: i64,
    pub completes: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RequiredJudgeWire {
    pub handle: String,
    pub owner: bool,
    pub related: bool,
    /// The judge's latest statement in the current round.
    pub statement: Option<JudgeStatementWire>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct JudgeStatementWire {
    pub judge: String,
    pub judgment: ExecutionJudgmentWire,
    pub reason: String,
    pub conditions: Option<String>,
    pub review_condition: String,
    pub topic_version: u64,
    pub stated_at_micros: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldJudgmentWire {
    pub round: u64,
    pub judgment: ExecutionJudgmentWire,
    pub topic_version: u64,
    pub held_at_micros: i64,
    pub statements: Vec<JudgeStatementWire>,
}
