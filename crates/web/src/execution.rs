// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-02 "Executions": work the team records and the joint judgments on it,
//! shown apart from agreement and official content.
use crate::workbench::{field_error_id, utc, Choice, FieldError, Fields, TextField};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::execution::*;
use ideapot_wire::ChangeKind;

/// Only these change the judges, the current official version or the executions.
const EXECUTION_KINDS: &[ChangeKind] = &[
    ChangeKind::Execution,
    ChangeKind::Topic,
    ChangeKind::Agreement,
];

#[cfg(feature = "server")]
fn service() -> Result<ideapot_application::ExecutionService, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ExecutionService::new(
        state
            .workbench_read
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_access
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state
            .topic_content
            .clone()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        state.clock_port.clone(),
    ))
}

#[cfg(feature = "server")]
fn ports() -> Result<ideapot_application::ExecutionPorts<'static>, ServerFnError> {
    let state = crate::app_state::app_state();
    Ok(ideapot_application::ExecutionPorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        reads: state
            .workbench_read
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

#[cfg(feature = "server")]
async fn principal() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
async fn viewer() -> Result<Uuid, ServerFnError> {
    let principal = principal().await?;
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}

#[cfg(feature = "server")]
fn reversibility(value: ReversibilityWire) -> ideapot_application::Reversibility {
    match value {
        ReversibilityWire::Reversible => ideapot_application::Reversibility::Reversible,
        ReversibilityWire::Irreversible => ideapot_application::Reversibility::Irreversible,
        ReversibilityWire::Unclassified => ideapot_application::Reversibility::Unclassified,
    }
}

#[cfg(feature = "server")]
fn judgment(value: ExecutionJudgmentWire) -> ideapot_application::ExecutionJudgment {
    match value {
        ExecutionJudgmentWire::Maintain => ideapot_application::ExecutionJudgment::Maintain,
        ExecutionJudgmentWire::Restrict => ideapot_application::ExecutionJudgment::Restrict,
        ExecutionJudgmentWire::Stop => ideapot_application::ExecutionJudgment::Stop,
        ExecutionJudgmentWire::Resume => ideapot_application::ExecutionJudgment::Resume,
    }
}

#[cfg(feature = "server")]
fn judgment_wire(value: ideapot_application::ExecutionJudgment) -> ExecutionJudgmentWire {
    match value {
        ideapot_application::ExecutionJudgment::Maintain => ExecutionJudgmentWire::Maintain,
        ideapot_application::ExecutionJudgment::Restrict => ExecutionJudgmentWire::Restrict,
        ideapot_application::ExecutionJudgment::Stop => ExecutionJudgmentWire::Stop,
        ideapot_application::ExecutionJudgment::Resume => ExecutionJudgmentWire::Resume,
    }
}

#[cfg(feature = "server")]
fn result_wire(receipt: ideapot_application::ExecutionReceipt) -> ExecutionResultWire {
    ExecutionResultWire {
        number: receipt.number,
        version: receipt.version,
        held: receipt.held.map(judgment_wire),
        cursor: receipt.cursor,
    }
}

/// Unreflected read for server tests.
#[cfg(feature = "server")]
pub async fn read_executions(topic_id: String) -> Result<ExecutionsWire, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    service()?
        .read_reflected(viewer, topic)
        .await
        .map(|(value, _)| value)
        .map_err(|error| ServerFnError::new(error.to_string()))
}

#[server]
pub async fn read_executions_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ExecutionsWire>, ServerFnError> {
    let viewer = viewer().await?;
    let topic = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let (value, position) = service()?
        .read_reflected(viewer, topic)
        .await
        .map_err(|error| ServerFnError::new(error.to_string()))?;
    crate::live_updates::reflected(value, position, minimum)
}

#[server]
pub async fn register_execution(
    request: RegisterExecutionWire,
) -> Result<ExecutionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::register_execution(
        &ports()?,
        &principal,
        ideapot_application::RegisterExecutionRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            official_version: request.official_version,
            name: request.name,
            description: request.description,
            assignee: request.assignee,
            reversibility: reversibility(request.reversibility),
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

#[server]
pub async fn record_execution_progress(
    request: RecordExecutionProgressWire,
) -> Result<ExecutionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::record_execution_progress(
        &ports()?,
        &principal,
        ideapot_application::RecordExecutionProgressRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            number: request.number,
            version: request.version,
            note: request.note,
            completes: request.completes,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

#[server]
pub async fn state_execution_judgment(
    request: StateExecutionJudgmentWire,
) -> Result<ExecutionResultWire, ServerFnError> {
    let principal = principal().await?;
    let receipt = ideapot_application::state_execution_judgment(
        &ports()?,
        &principal,
        ideapot_application::StateExecutionJudgmentRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            number: request.number,
            version: request.version,
            judgment: judgment(request.judgment),
            reason: request.reason,
            conditions: request.conditions,
            review_condition: request.review_condition,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(result_wire(receipt))
}

// ── Wording ────────────────────────────────────────────────────────────────

pub(crate) fn kind(judgment: ExecutionJudgmentWire) -> &'static str {
    match judgment {
        ExecutionJudgmentWire::Maintain => "Maintain",
        ExecutionJudgmentWire::Restrict => "Restrict",
        ExecutionJudgmentWire::Stop => "Stop",
        ExecutionJudgmentWire::Resume => "Resume",
    }
}

/// The radio value of a judgment; the same snake_case string as on the wire.
fn judgment_value(judgment: ExecutionJudgmentWire) -> &'static str {
    match judgment {
        ExecutionJudgmentWire::Maintain => "maintain",
        ExecutionJudgmentWire::Restrict => "restrict",
        ExecutionJudgmentWire::Stop => "stop",
        ExecutionJudgmentWire::Resume => "resume",
    }
}

pub(crate) fn state_attr(state: ExecutionStateWire) -> &'static str {
    match state {
        ExecutionStateWire::NotJudged => "not_judged",
        ExecutionStateWire::Maintained => "maintained",
        ExecutionStateWire::Restricted => "restricted",
        ExecutionStateWire::Stopped => "stopped",
        ExecutionStateWire::Resumed => "resumed",
        ExecutionStateWire::Halted => "halted",
    }
}

pub(crate) fn state_text(state: ExecutionStateWire) -> &'static str {
    match state {
        ExecutionStateWire::NotJudged => "Execution state: Not judged",
        ExecutionStateWire::Maintained => "Execution state: Maintained",
        ExecutionStateWire::Restricted => {
            "Execution state: Restricted. The conditions are in the judgment that holds."
        }
        ExecutionStateWire::Stopped => "Execution state: Stopped. Progress and completion are refused until every required judge states Resume.",
        ExecutionStateWire::Resumed => "Execution state: Resumed",
        ExecutionStateWire::Halted => "Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume.",
    }
}

/// Whether the execution's state refuses progress and completion.
fn refuses_progress(state: ExecutionStateWire) -> bool {
    matches!(
        state,
        ExecutionStateWire::Stopped | ExecutionStateWire::Halted
    )
}

fn request_attr(effect: JudgmentRequestEffectWire) -> &'static str {
    match effect {
        JudgmentRequestEffectWire::Halted => "halted",
        JudgmentRequestEffectWire::JudgmentNeeded => "judgment_needed",
    }
}

/// The open judgment request of an execution that is not completed.
fn open_request(execution: &ExecutionWire) -> Option<ExecutionJudgmentRequestWire> {
    execution.judgment_request.filter(|_| !execution.completed)
}

fn request_text(request: &ExecutionJudgmentRequestWire) -> String {
    let ExecutionJudgmentRequestWire {
        reconsideration: r,
        official_version: v,
        topic_version: t,
        ..
    } = *request;
    match (request.effect, request.reconsideration_open) {
        (JudgmentRequestEffectWire::Halted, true) => format!(
            "Judgment requested at Topic v{t}: official version {v} is under reconsideration (reconsideration {r}). This execution is treated as irreversible, so it is halted until every required judge states the same judgment."
        ),
        (JudgmentRequestEffectWire::Halted, false) => format!(
            "Judgment requested at Topic v{t} for reconsideration {r} of official version {v}. The reconsideration is closed, but this execution stays halted until every required judge states the same judgment."
        ),
        (JudgmentRequestEffectWire::JudgmentNeeded, true) => format!(
            "Judgment needed since Topic v{t}: official version {v} is under reconsideration (reconsideration {r}). This execution is reversible, so it may continue while every required judge states a judgment with its risk and conditions."
        ),
        (JudgmentRequestEffectWire::JudgmentNeeded, false) => format!(
            "Judgment needed since Topic v{t} for reconsideration {r} of official version {v}. The reconsideration is closed; the judgment is still needed."
        ),
    }
}

pub(crate) fn reversibility_text(reversibility: ReversibilityWire) -> &'static str {
    match reversibility {
        ReversibilityWire::Reversible => "Reversible",
        ReversibilityWire::Irreversible => "Irreversible",
        ReversibilityWire::Unclassified => "Unclassified — treated as irreversible",
    }
}

fn link_text(linked: u64, current: Option<u64>) -> String {
    match current {
        Some(current) if current != linked => format!(
            "Linked to official version {linked}. The current official version is {current}."
        ),
        _ => format!("Linked to official version {linked}."),
    }
}

fn progress_status(execution: &ExecutionWire) -> &'static str {
    if execution.completed {
        "Progress: Completed"
    } else if execution.progress.is_empty() {
        "Progress: Not started"
    } else {
        "Progress: In progress"
    }
}

fn progress_line(progress: &ExecutionProgressWire) -> String {
    let at = utc(progress.recorded_at_micros);
    if progress.completes {
        format!(
            "{} · {at}: Completed — {}",
            progress.recorded_by, progress.note
        )
    } else {
        format!("{} · {at}: {}", progress.recorded_by, progress.note)
    }
}

fn statement_detail(statement: &JudgeStatementWire) -> String {
    format!(
        "{} · Risk and conditions: {} · Review when: {}",
        statement.reason,
        statement.conditions.as_deref().unwrap_or("None stated"),
        statement.review_condition
    )
}

fn judge_line(judge: &RequiredJudgeWire) -> String {
    let role = match (judge.owner, judge.related) {
        (true, true) => "topic owner, related member",
        (true, false) => "topic owner",
        (false, _) => "related member",
    };
    match &judge.statement {
        Some(statement) => format!(
            "{} ({role}) — {}: {}",
            judge.handle,
            kind(statement.judgment),
            statement_detail(statement)
        ),
        None => format!("{} ({role}) — not stated in this round", judge.handle),
    }
}

const HOLDS_ONLY_WHEN: &str =
    "A judgment holds only when every required judge states the same judgment.";

/// The current round's line; absent when nobody stated in this round and a
/// judgment already holds (the holding judgment says it all).
fn judgment_line(execution: &ExecutionWire) -> Option<String> {
    match execution.round_status {
        RoundStatusWire::NotStated if execution.held.is_empty() => {
            Some("No judgment recorded.".into())
        }
        RoundStatusWire::NotStated => None,
        RoundStatusWire::Pending => Some(match execution.pending_reason {
            Some(PendingReasonWire::Differ) => format!(
                "Judgment pending: the required judges stated different judgments. {HOLDS_ONLY_WHEN}"
            ),
            Some(PendingReasonWire::OwnerNotMember) => {
                "Judgment pending: the topic owner is not a current member, so no judgment can hold.".into()
            }
            Some(PendingReasonWire::TooFewJudges) => {
                "Judgment pending: a judgment needs the topic owner and at least one related member.".into()
            }
            Some(PendingReasonWire::JudgesChanged) => {
                "Judgment pending: the required judges changed. A required judge must state again for the judgment to hold.".into()
            }
            Some(PendingReasonWire::Missing) | None => {
                let stated = execution
                    .judges
                    .iter()
                    .filter(|judge| judge.statement.is_some())
                    .count();
                format!(
                    "Judgment pending: {stated} of {} required judges stated. {HOLDS_ONLY_WHEN}",
                    execution.judges.len()
                )
            }
        }),
    }
}

fn held_line(held: &HeldJudgmentWire) -> String {
    let kind = kind(held.judgment);
    format!(
        "Judgment holds: {kind}. Every required judge stated {kind} in round {} at Topic v{}.",
        held.round, held.topic_version
    )
}

fn held_statement_line(statement: &JudgeStatementWire) -> String {
    format!("{}: {}", statement.judge, statement_detail(statement))
}

pub(crate) const CONFLICT: &str = "Context changed since you loaded it; reload to compare";
const CONFLICT_TEXT: &str =
    "Not recorded: the topic or this execution changed. Reload executions and try again.";

/// How a submission failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Failure {
    /// The server may or may not have recorded it; only the exact retained
    /// request is sent again to confirm.
    Unknown,
    /// Not recorded: the topic or this execution changed. The next explicit
    /// reload forgets the command.
    Conflict,
    /// Not recorded, in the server's wording (an unavailable topic says so).
    Rejected(String),
}

pub(crate) fn failure(error: &ServerFnError) -> Failure {
    match error {
        ServerFnError::ServerError { message, .. } => match message.as_str() {
            CONFLICT => Failure::Conflict,
            "not found" => Failure::Rejected("Topic unavailable".into()),
            "Topic workbench unavailable" | "unavailable" => Failure::Unknown,
            other => Failure::Rejected(other.into()),
        },
        _ => Failure::Unknown,
    }
}

// ── Client validation: the server's limits and wording ─────────────────────

const NAME: &str = "Execution name";
const DESCRIPTION: &str = "Description";
const ASSIGNEE: &str = "Assignee";
const REVERSIBILITY: &str = "Reversibility";
const PROGRESS_NOTE: &str = "Progress note";
const COMPLETION_NOTE: &str = "Completion note";
const JUDGMENT: &str = "Judgment";
const REASON: &str = "Reason";
const CONDITIONS: &str = "Risk and conditions";
const REVIEW_CONDITION: &str = "Review condition";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum TextProblem {
    Empty,
    Control,
    TooLong,
}

/// Trims and checks emptiness, control characters (a block keeps `\n`) and
/// the character count, in the server's order.
fn checked(text: &str, max_chars: usize, block: bool) -> Result<String, TextProblem> {
    let text = text.trim();
    if text.is_empty() {
        return Err(TextProblem::Empty);
    }
    if text
        .chars()
        .any(|c| c.is_control() && !(block && c == '\n'))
    {
        return Err(TextProblem::Control);
    }
    if text.chars().count() > max_chars {
        return Err(TextProblem::TooLong);
    }
    Ok(text.to_owned())
}

/// Messages for `Empty`, `Control` and `TooLong`.
pub(crate) type Wording = [&'static str; 3];

pub(crate) fn check(
    errors: &mut Fields,
    field: &'static str,
    text: &str,
    max_chars: usize,
    block: bool,
    wording: Wording,
) -> Option<String> {
    match checked(text, max_chars, block) {
        Ok(text) => Some(text),
        Err(problem) => {
            let message = match problem {
                TextProblem::Empty => wording[0],
                TextProblem::Control => wording[1],
                TextProblem::TooLong => wording[2],
            };
            errors.insert(field.into(), message.into());
            None
        }
    }
}

fn get(fields: &Fields, name: &str) -> String {
    fields.get(name).cloned().unwrap_or_default()
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct RegisterInput {
    name: String,
    description: String,
    assignee: String,
    reversibility: ReversibilityWire,
}

fn validate_register(fields: &Fields) -> Result<RegisterInput, Fields> {
    let mut errors = Fields::new();
    let name = check(
        &mut errors,
        NAME,
        &get(fields, NAME),
        120,
        false,
        [
            "Name the execution.",
            "Keep the execution name on one line.",
            "Keep the execution name to 120 characters or fewer.",
        ],
    );
    let description = check(
        &mut errors,
        DESCRIPTION,
        &get(fields, DESCRIPTION),
        2000,
        true,
        [
            "Describe the execution.",
            "Remove control characters from the description.",
            "Keep the description to 2000 characters or fewer.",
        ],
    );
    let assignee = get(fields, ASSIGNEE).trim().to_owned();
    if assignee.is_empty() {
        errors.insert(
            ASSIGNEE.into(),
            "Choose a related member as the assignee.".into(),
        );
    }
    let reversibility = match get(fields, REVERSIBILITY).as_str() {
        "reversible" => Some(ReversibilityWire::Reversible),
        "irreversible" => Some(ReversibilityWire::Irreversible),
        "unclassified" => Some(ReversibilityWire::Unclassified),
        _ => {
            errors.insert(
                REVERSIBILITY.into(),
                "Choose whether the execution can be reversed.".into(),
            );
            None
        }
    };
    match (name, description, reversibility) {
        (Some(name), Some(description), Some(reversibility)) if errors.is_empty() => {
            Ok(RegisterInput {
                name,
                description,
                assignee,
                reversibility,
            })
        }
        _ => Err(errors),
    }
}

fn validate_note(fields: &Fields, completes: bool) -> Result<String, Fields> {
    let (field, empty) = if completes {
        (COMPLETION_NOTE, "Write a completion note.")
    } else {
        (PROGRESS_NOTE, "Write a progress note.")
    };
    let mut errors = Fields::new();
    check(
        &mut errors,
        field,
        &get(fields, field),
        1000,
        true,
        [
            empty,
            "Remove control characters from the note.",
            "Keep the note to 1000 characters or fewer.",
        ],
    )
    .ok_or(errors)
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct JudgmentInput {
    judgment: ExecutionJudgmentWire,
    reason: String,
    conditions: Option<String>,
    review_condition: String,
}

const CONDITIONS_REQUIRED: &str = "State the risk and conditions for this judgment.";

fn validate_judgment(
    fields: &Fields,
    allowed: &[ExecutionJudgmentWire],
) -> Result<JudgmentInput, Fields> {
    let mut errors = Fields::new();
    let chosen = get(fields, JUDGMENT);
    let judgment = allowed
        .iter()
        .copied()
        .find(|judgment| judgment_value(*judgment) == chosen);
    if judgment.is_none() {
        errors.insert(JUDGMENT.into(), "Choose a judgment.".into());
    }
    let reason = check(
        &mut errors,
        REASON,
        &get(fields, REASON),
        1000,
        true,
        [
            "Give a reason for your judgment.",
            "Remove control characters from the reason.",
            "Keep the reason to 1000 characters or fewer.",
        ],
    );
    let conditions_text = get(fields, CONDITIONS);
    let conditions = if conditions_text.trim().is_empty() {
        if judgment.is_some_and(|judgment| judgment != ExecutionJudgmentWire::Stop) {
            errors.insert(CONDITIONS.into(), CONDITIONS_REQUIRED.into());
        }
        None
    } else {
        check(
            &mut errors,
            CONDITIONS,
            &conditions_text,
            1000,
            true,
            [
                CONDITIONS_REQUIRED,
                "Remove control characters from the risk and conditions.",
                "Keep the risk and conditions to 1000 characters or fewer.",
            ],
        )
    };
    let review_condition = check(
        &mut errors,
        REVIEW_CONDITION,
        &get(fields, REVIEW_CONDITION),
        500,
        true,
        [
            "State when this judgment should be reviewed.",
            "Remove control characters from the review condition.",
            "Keep the review condition to 500 characters or fewer.",
        ],
    );
    match (judgment, reason, review_condition) {
        (Some(judgment), Some(reason), Some(review_condition)) if errors.is_empty() => {
            Ok(JudgmentInput {
                judgment,
                reason,
                conditions,
                review_condition,
            })
        }
        _ => Err(errors),
    }
}

// ── Command retry: a request keeps its command id until it is settled ─────

pub(crate) trait Command: Clone + PartialEq {
    fn command_id(&self) -> Uuid;
    fn with_command_id(self, command_id: Uuid) -> Self;
}

impl Command for RegisterExecutionWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for RecordExecutionProgressWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for StateExecutionJudgmentWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

/// The retained request when the input is unchanged, otherwise a new command.
fn retained<T: Command>(previous: Option<T>, candidate: T) -> T {
    match previous {
        Some(previous) if candidate.clone().with_command_id(previous.command_id()) == previous => {
            previous
        }
        _ => candidate.with_command_id(Uuid::now_v7()),
    }
}

/// A command controller's retained request. A sent request stays until the
/// server confirms it; an unknown outcome is confirmed only by sending that
/// exact request again, and only a conflict lets an explicit reload start a
/// new command at the current version.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Retry<T> {
    pub(crate) request: Option<T>,
    /// The version the input was drafted against.
    pub(crate) draft: Option<u64>,
    pub(crate) pending: bool,
    pub(crate) unknown: bool,
    pub(crate) conflicted: bool,
}

impl<T: Command> Retry<T> {
    pub(crate) fn new() -> Self {
        Self {
            request: None,
            draft: None,
            pending: false,
            unknown: false,
            conflicted: false,
        }
    }

    /// The first edit pins the version the input is drafted against.
    pub(crate) fn drafting(&mut self, version: u64) {
        self.draft = Some(self.draft.unwrap_or(version));
    }

    /// A submission of the new-command form: none while a request is in
    /// flight or its outcome is unknown, otherwise the retained request for
    /// unchanged input or a new command.
    pub(crate) fn submit(&mut self, version: u64, candidate: impl FnOnce(u64) -> T) -> Option<T> {
        if self.pending || self.unknown {
            return None;
        }
        let version = *self.draft.get_or_insert(version);
        let request = retained(self.request.take(), candidate(version));
        self.request = Some(request.clone());
        self.pending = true;
        self.conflicted = false;
        Some(request)
    }

    /// The exact retained request, to confirm an unknown outcome.
    pub(crate) fn recover(&mut self) -> Option<T> {
        if self.pending || !self.unknown {
            return None;
        }
        let request = self.request.clone()?;
        self.pending = true;
        Some(request)
    }

    pub(crate) fn succeeded(&mut self) {
        *self = Self::new();
    }

    pub(crate) fn failed(&mut self, failure: &Failure) {
        self.pending = false;
        self.unknown = *failure == Failure::Unknown;
        self.conflicted = *failure == Failure::Conflict;
    }

    /// An explicit reload forgets only a conflicted command; an in-flight or
    /// unknown one keeps its exact request.
    pub(crate) fn reloaded(&mut self) {
        if self.conflicted {
            *self = Self::new();
        }
    }
}

// ── Outcome lines ──────────────────────────────────────────────────────────

#[derive(Debug, Clone, PartialEq, Eq)]
struct Outcome {
    seq: u64,
    success: bool,
    text: String,
}

/// One result line per execution (and one for registration); a new outcome
/// remounts the line so a success takes focus each time.
#[derive(Clone, Copy, PartialEq)]
struct OutcomeSlot {
    current: Signal<Option<Outcome>>,
    seq: Signal<u64>,
}

impl OutcomeSlot {
    fn clear(mut self) {
        self.current.set(None);
    }
    fn report(mut self, success: bool, text: String) {
        let seq = *self.seq.peek() + 1;
        self.seq.set(seq);
        self.current.set(Some(Outcome { seq, success, text }));
    }
}

fn use_outcome_slot(reload_generation: u64) -> OutcomeSlot {
    let slot = OutcomeSlot {
        current: use_signal(|| None),
        seq: use_signal(|| 0),
    };
    let mut applied = use_signal(|| reload_generation);
    use_effect(use_reactive!(|reload_generation| {
        if *applied.peek() != reload_generation {
            applied.set(reload_generation);
            slot.clear();
        }
    }));
    slot
}

#[component]
fn OutcomeLine(id: String, slot: OutcomeSlot) -> Element {
    rsx! {
        for outcome in (slot.current)() {
            OutcomeText { key: "{outcome.seq}", id: id.clone(), outcome }
        }
    }
}

#[component]
fn OutcomeText(id: String, outcome: Outcome) -> Element {
    if outcome.success {
        rsx! {
            p { id, role: "status", tabindex: "-1",
                onmounted: move |event| { spawn(async move { let _ = event.set_focus(true).await; }); },
                "{outcome.text}"
            }
        }
    } else {
        rsx! { p { role: "alert", "{outcome.text}" } }
    }
}

/// A command controller's retained request. The controller stays mounted
/// while its form comes and goes, so a reload, a live change or a lost
/// permission cannot drop it; the reload only forgets a conflicted command.
pub(crate) fn use_retry<T: Command + 'static>(reload_generation: u64) -> Signal<Retry<T>> {
    let mut retry = use_signal(Retry::<T>::new);
    let mut applied = use_signal(|| reload_generation);
    use_effect(use_reactive!(|reload_generation| {
        if *applied.peek() != reload_generation {
            applied.set(reload_generation);
            if retry.peek().conflicted {
                retry.write().reloaded();
            }
        }
    }));
    retry
}

/// Settles a sent request: the confirmed result, or `None` after a definitive
/// failure was reported or an unknown outcome was kept for confirmation.
fn settle<T: Command + 'static>(
    mut retry: Signal<Retry<T>>,
    slot: OutcomeSlot,
    sent: Result<ExecutionResultWire, ServerFnError>,
) -> Option<ExecutionResultWire> {
    match sent {
        Ok(result) => {
            retry.write().succeeded();
            Some(result)
        }
        Err(error) => {
            let failure = failure(&error);
            retry.write().failed(&failure);
            match failure {
                Failure::Unknown => {}
                Failure::Conflict => slot.report(false, CONFLICT_TEXT.into()),
                Failure::Rejected(text) => slot.report(false, text),
            }
            None
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct RecoveryWording {
    reason: &'static str,
    label: &'static str,
    busy: &'static str,
}

const REGISTER_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Outcome unknown: the registration may or may not have been recorded. Register again to confirm; the same request is reused.",
    label: "Register again to confirm",
    busy: "Confirming registration…",
};
const PROGRESS_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Outcome unknown: the progress note may or may not have been recorded. Record progress again to confirm; the same request is reused.",
    label: "Record progress again to confirm",
    busy: "Confirming progress…",
};
const COMPLETION_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Outcome unknown: the completion may or may not have been recorded. Record completion again to confirm; the same request is reused.",
    label: "Record completion again to confirm",
    busy: "Confirming completion…",
};
const JUDGMENT_RECOVERY: RecoveryWording = RecoveryWording {
    reason: "Outcome unknown: your judgment may or may not have been recorded. State judgment again to confirm; the same request is reused.",
    label: "State judgment again to confirm",
    busy: "Confirming judgment…",
};

/// Recovery stays outside the new-command form, which is hidden meanwhile, so
/// live changes cannot discard an unconfirmed command or replace it with a
/// different one.
#[component]
fn Recovery(
    id: String,
    wording: RecoveryWording,
    pending: bool,
    onretry: EventHandler<MouseEvent>,
) -> Element {
    let reason = format!("{id}-reason");
    rsx! {
        p { id: "{reason}", role: "alert", class: "mt-4", "{wording.reason}" }
        button { id, r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3", "aria-describedby": "{reason}", disabled: pending, onclick: move |event| onretry.call(event),
            if pending { "{wording.busy}" } else { "{wording.label}" }
        }
    }
}

// ── Components ─────────────────────────────────────────────────────────────

#[component]
pub fn Executions(topic_id: String) -> Element {
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(Some(topic_id.clone()), EXECUTION_KINDS);
    let mut reload = use_signal(|| 0_u64);
    let mut hydrated = use_signal(|| false);
    use_effect(move || hydrated.set(true));
    let mut snapshot = use_signal(|| None::<(ExecutionsWire, String)>);
    let topic = Uuid::parse_str(&topic_id).ok();
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let minimum = minimum();
        async move {
            // A burst of changes restarts this read; waiting briefly first lets
            // only the last one of the burst reach the server.
            #[cfg(feature = "web")]
            if minimum.is_some() {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            let result = crate::live_updates::read_reflected(|| {
                read_executions_reflected(topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result
        }
    }));
    let response = resource.read();
    let denied = matches!(
        &*response,
        Some(Err(ServerFnError::ServerError { message, .. })) if message == "not found"
    );
    if denied {
        if snapshot.peek().is_some() {
            snapshot.set(None);
        }
    } else if let Some(Ok(value)) = &*response {
        if snapshot.peek().as_ref() != Some(value) {
            snapshot.set(Some(value.clone()));
        }
    }
    let failed = matches!(&*response, Some(Err(_)));
    drop(response);
    rsx! {
        section { "data-component": "executions", "data-hydrated": "{hydrated}", "aria-labelledby": "executions-heading", class: "mt-5 rounded border border-rule p-5",
            h2 { id: "executions-heading", class: "text-doc-h3", "Executions" }
            p { id: "executions-separate", "Executions are work the team records. Their states and judgments are separate from agreement and official content: maintaining an execution is not agreement." }
            button { r#type: "button", class: "mt-2 rounded border border-rule px-3 py-2", onclick: move |_| reload += 1, "Reload executions" }
            if denied {
                p { role: "alert", "Topic unavailable" }
            } else if let (Some((data, cursor)), Some(topic)) = (snapshot(), topic) {
                div { "data-reflected-cursor": "{cursor}",
                    if failed {
                        p { role: "alert", "Executions could not be loaded." }
                        button { r#type: "button", onclick: move |_| resource.restart(), "Retry executions" }
                    }
                    ExecutionRecords { topic_id: topic, data, reload_generation: reload(), oncommitted: move |_| resource.restart() }
                }
            } else if failed {
                p { role: "alert", "Executions could not be loaded." }
                button { r#type: "button", onclick: move |_| resource.restart(), "Retry executions" }
            } else {
                p { role: "status", "Loading executions…" }
            }
        }
    }
}

#[component]
fn ExecutionRecords(
    topic_id: Uuid,
    data: ExecutionsWire,
    reload_generation: u64,
    oncommitted: EventHandler<()>,
) -> Element {
    rsx! {
        if data.executions.is_empty() {
            p { "No executions recorded." }
        } else {
            ol { id: "execution-list", class: "mt-3 flex flex-col gap-4",
                for execution in data.executions.iter() {
                    ExecutionItem { key: "{execution.number}", topic_id, execution: execution.clone(), current_official_version: data.current_official_version, reload_generation, oncommitted }
                }
            }
        }
        RegisterCommand { topic_id, may_register: data.viewer_may_register, official_version: data.current_official_version, assignable: data.assignable.clone(), reload_generation, oncommitted }
    }
}

#[component]
fn ExecutionItem(
    topic_id: Uuid,
    execution: ExecutionWire,
    current_official_version: Option<u64>,
    reload_generation: u64,
    oncommitted: EventHandler<()>,
) -> Element {
    let slot = use_outcome_slot(reload_generation);
    let n = execution.number;
    let records_progress = execution.viewer_may_record_progress
        && !execution.completed
        && !refuses_progress(execution.state);
    let request = open_request(&execution);
    rsx! {
        li { id: "execution-{n}", "data-execution-state": state_attr(execution.state), "data-judgment-request": request.map(|request| request_attr(request.effect)), class: "rounded border border-rule p-4",
            h3 { class: "font-semibold", "Execution {n}: {execution.name}" }
            p { class: "whitespace-pre-wrap", "{execution.description}" }
            p { "Assignee: {execution.assignee} · Registered by {execution.registered_by} · {utc(execution.registered_at_micros)}" }
            p { id: "execution-{n}-link", "{link_text(execution.official_version, current_official_version)}" }
            p { id: "execution-{n}-reversibility", "{reversibility_text(execution.reversibility)}" }
            if let Some(request) = request {
                p { id: "execution-{n}-request", "{request_text(&request)}" }
            }
            p { id: "execution-{n}-state", "{state_text(execution.state)}" }
            p { id: "execution-{n}-progress", "{progress_status(&execution)}" }
            if !execution.progress.is_empty() {
                ol { for (index, progress) in execution.progress.iter().enumerate() { li { key: "{index}", "{progress_line(progress)}" } } }
            }
            h4 { class: "mt-3 font-semibold", "Required judges" }
            ul { id: "execution-{n}-judges",
                for judge in execution.judges.iter() { li { key: "{judge.handle}", "{judge_line(judge)}" } }
            }
            if let Some(line) = judgment_line(&execution) {
                p { id: "execution-{n}-judgment", "{line}" }
            }
            if let Some(held) = execution.held.first() {
                div { id: "execution-{n}-held",
                    p { "{held_line(held)}" }
                    ul { for (index, statement) in held.statements.iter().enumerate() { li { key: "{index}", "{held_statement_line(statement)}" } } }
                }
            }
            if execution.held.len() > 1 {
                details {
                    summary { "Earlier judgments" }
                    ol { for held in execution.held.iter().skip(1) { li { key: "{held.round}", "Round {held.round}: {kind(held.judgment)} at Topic v{held.topic_version}" } } }
                }
            }
            // The command controllers stay mounted whatever the permissions,
            // completion or state, so a request in flight still reports its
            // result and an unknown outcome keeps its recovery.
            for completes in [false, true] {
                ProgressCommand { key: "{completes}", topic_id, number: n, version: execution.version, completes, allowed: records_progress, reload_generation, slot, oncommitted }
            }
            JudgmentCommand { topic_id, number: n, version: execution.version, allowed: execution.allowed_judgments.clone(), reload_generation, slot, oncommitted }
            if execution.allowed_judgments.is_empty() && !execution.completed {
                p { "Only the topic owner and related members state judgments on executions." }
            }
            OutcomeLine { id: format!("execution-{n}-result"), slot }
        }
    }
}

#[component]
fn RegisterCommand(
    topic_id: Uuid,
    may_register: bool,
    official_version: Option<u64>,
    assignable: Vec<String>,
    reload_generation: u64,
    oncommitted: EventHandler<()>,
) -> Element {
    let slot = use_outcome_slot(reload_generation);
    let mut retry = use_retry::<RegisterExecutionWire>(reload_generation);
    let mut fields = use_signal(Fields::new);
    let mut errors = use_signal(Fields::new);
    let (pending, unknown) = {
        let retry = retry.read();
        (retry.pending, retry.unknown)
    };
    let scope = "execution-register".to_owned();
    let recovery = format!("{scope}-recovery");
    let assignees: Vec<(String, String)> = assignable
        .iter()
        .map(|handle| (handle.clone(), handle.clone()))
        .collect();
    let reversibility_options = vec![
        ("reversible".to_owned(), "Reversible".to_owned()),
        ("irreversible".to_owned(), "Irreversible".to_owned()),
        (
            "unclassified".to_owned(),
            "Unclassified (treated as irreversible)".to_owned(),
        ),
    ];
    let send = move |request: RegisterExecutionWire| {
        slot.clear();
        spawn(async move {
            if let Some(result) = settle(retry, slot, register_execution(request).await) {
                fields.write().clear();
                slot.report(true, format!("Execution {} registered.", result.number));
                oncommitted.call(());
            }
        });
    };
    rsx! {
        if !may_register {
            p { "Only related members can register executions." }
        } else if let Some(official_version) = official_version {
            if !unknown {
                details { class: "mt-5 rounded border border-rule p-4",
                    summary { "Register execution" }
                    form { "aria-label": "Register execution",
                        oninput: move |_| { if retry.peek().draft.is_none() { retry.write().drafting(official_version); } },
                        onchange: move |_| { if retry.peek().draft.is_none() { retry.write().drafting(official_version); } },
                        onsubmit: move |event| {
                            event.prevent_default();
                            let input = match validate_register(&fields.read()) {
                                Ok(input) => input,
                                Err(found) => { errors.set(found); return; }
                            };
                            errors.write().clear();
                            let request = retry.write().submit(official_version, |official_version| RegisterExecutionWire {
                                command_id: Uuid::nil(),
                                topic_id,
                                official_version,
                                name: input.name,
                                description: input.description,
                                assignee: input.assignee,
                                reversibility: input.reversibility,
                            });
                            if let Some(request) = request { send(request); }
                        },
                        fieldset { disabled: pending,
                            p { "Links to official version {official_version}." }
                            TextField { name: NAME, fields, errors, scope: scope.clone() }
                            TextField { name: DESCRIPTION, fields, errors, scope: scope.clone(), multiline: true }
                            Choice { name: ASSIGNEE, options: assignees, fields, errors, scope: scope.clone() }
                            Choice { name: REVERSIBILITY, options: reversibility_options, fields, errors, scope: scope.clone() }
                            button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                                if pending { "Registering…" } else { "Register execution" }
                            }
                        }
                    }
                }
            }
        } else {
            p { "Register executions after the decision is official." }
        }
        if unknown {
            Recovery { id: recovery, wording: REGISTER_RECOVERY, pending,
                onretry: move |_| { let request = retry.write().recover(); if let Some(request) = request { send(request); } }
            }
        }
        OutcomeLine { id: format!("{scope}-result"), slot }
    }
}

#[component]
fn ProgressCommand(
    topic_id: Uuid,
    number: u64,
    version: u64,
    completes: bool,
    allowed: bool,
    reload_generation: u64,
    slot: OutcomeSlot,
    oncommitted: EventHandler<()>,
) -> Element {
    let mut retry = use_retry::<RecordExecutionProgressWire>(reload_generation);
    let mut fields = use_signal(Fields::new);
    let mut errors = use_signal(Fields::new);
    let (pending, unknown) = {
        let retry = retry.read();
        (retry.pending, retry.unknown)
    };
    let (label, field, busy, scope, wording) = if completes {
        (
            "Record completion",
            COMPLETION_NOTE,
            "Recording completion…",
            format!("execution-{number}-record-completion"),
            COMPLETION_RECOVERY,
        )
    } else {
        (
            "Record progress",
            PROGRESS_NOTE,
            "Recording progress…",
            format!("execution-{number}-record-progress"),
            PROGRESS_RECOVERY,
        )
    };
    let recovery = format!("{scope}-recovery");
    let send = move |request: RecordExecutionProgressWire| {
        slot.clear();
        spawn(async move {
            if settle(retry, slot, record_execution_progress(request).await).is_some() {
                fields.write().clear();
                slot.report(
                    true,
                    if completes {
                        "Completion recorded."
                    } else {
                        "Progress recorded."
                    }
                    .into(),
                );
                oncommitted.call(());
            }
        });
    };
    rsx! {
        if allowed && !unknown {
            details { class: "mt-4 rounded border border-rule p-4",
                summary { "{label}" }
                form { "aria-label": "{label}",
                    oninput: move |_| { if retry.peek().draft.is_none() { retry.write().drafting(version); } },
                    onsubmit: move |event| {
                        event.prevent_default();
                        let note = match validate_note(&fields.read(), completes) {
                            Ok(note) => note,
                            Err(found) => { errors.set(found); return; }
                        };
                        errors.write().clear();
                        let request = retry.write().submit(version, |version| RecordExecutionProgressWire {
                            command_id: Uuid::nil(),
                            topic_id,
                            number,
                            version,
                            note,
                            completes,
                        });
                        if let Some(request) = request { send(request); }
                    },
                    fieldset { disabled: pending,
                        TextField { name: field, fields, errors, scope, multiline: true }
                        button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                            if pending { "{busy}" } else { "{label}" }
                        }
                    }
                }
            }
        }
        if unknown {
            Recovery { id: recovery, wording, pending,
                onretry: move |_| { let request = retry.write().recover(); if let Some(request) = request { send(request); } }
            }
        }
    }
}

#[component]
fn JudgmentCommand(
    topic_id: Uuid,
    number: u64,
    version: u64,
    allowed: Vec<ExecutionJudgmentWire>,
    reload_generation: u64,
    slot: OutcomeSlot,
    oncommitted: EventHandler<()>,
) -> Element {
    let mut retry = use_retry::<StateExecutionJudgmentWire>(reload_generation);
    let mut fields = use_signal(Fields::new);
    let mut errors = use_signal(Fields::new);
    let (pending, unknown) = {
        let retry = retry.read();
        (retry.pending, retry.unknown)
    };
    let scope = format!("execution-{number}-state-judgment");
    let recovery = format!("{scope}-recovery");
    let selected = get(&fields.read(), JUDGMENT);
    let judgment_error_id = errors
        .read()
        .contains_key(JUDGMENT)
        .then(|| field_error_id(&scope, JUDGMENT));
    let hint_id = format!("execution-{number}-conditions-hint");
    let conditions = get(&fields.read(), CONDITIONS);
    let conditions_error = errors.read().contains_key(CONDITIONS);
    let conditions_described = if conditions_error {
        format!("{hint_id} {}", field_error_id(&scope, CONDITIONS))
    } else {
        hint_id.clone()
    };
    let radio_name = format!("execution-{number}-judgment-choice");
    let submit_allowed = allowed.clone();
    let send = move |request: StateExecutionJudgmentWire| {
        slot.clear();
        spawn(async move {
            if let Some(result) = settle(retry, slot, state_execution_judgment(request).await) {
                fields.write().clear();
                let text = match result.held {
                    Some(held) => format!("Judgment recorded. The judgment now holds: {}.", kind(held)),
                    None => "Judgment recorded. It holds only when every required judge states the same judgment.".into(),
                };
                slot.report(true, text);
                oncommitted.call(());
            }
        });
    };
    rsx! {
        if !allowed.is_empty() && !unknown {
            details { class: "mt-4 rounded border border-rule p-4",
                summary { "State judgment" }
                form { "aria-label": "State judgment",
                    oninput: move |_| { if retry.peek().draft.is_none() { retry.write().drafting(version); } },
                    onchange: move |_| { if retry.peek().draft.is_none() { retry.write().drafting(version); } },
                    onsubmit: move |event| {
                        event.prevent_default();
                        let input = match validate_judgment(&fields.read(), &submit_allowed) {
                            Ok(input) => input,
                            Err(found) => { errors.set(found); return; }
                        };
                        errors.write().clear();
                        let request = retry.write().submit(version, |version| StateExecutionJudgmentWire {
                            command_id: Uuid::nil(),
                            topic_id,
                            number,
                            version,
                            judgment: input.judgment,
                            reason: input.reason,
                            conditions: input.conditions,
                            review_condition: input.review_condition,
                        });
                        if let Some(request) = request { send(request); }
                    },
                    fieldset { disabled: pending,
                        p { "Your judgment is visible to every topic member. It holds only when every required judge states the same judgment in this round." }
                        fieldset { class: "mt-3", "aria-describedby": judgment_error_id,
                            legend { "{JUDGMENT}" }
                            for judgment in allowed.iter().copied() {
                                label { key: "{judgment_value(judgment)}", class: "mr-4 inline-flex gap-1",
                                    input { r#type: "radio", name: "{radio_name}", value: judgment_value(judgment), checked: selected == judgment_value(judgment),
                                        onchange: move |_| { fields.write().insert(JUDGMENT.into(), judgment_value(judgment).into()); errors.write().remove(JUDGMENT); }
                                    }
                                    "{kind(judgment)}"
                                }
                            }
                        }
                        FieldError { name: JUDGMENT, errors, scope: scope.clone() }
                        TextField { name: REASON, fields, errors, scope: scope.clone(), multiline: true }
                        label { class: "mt-3 flex flex-col gap-1", "{CONDITIONS}"
                            textarea {
                                class: "rounded border border-border-default bg-surface-base p-3", value: "{conditions}",
                                "aria-invalid": conditions_error.then_some("true"),
                                "aria-describedby": "{conditions_described}",
                                oninput: move |event| { fields.write().insert(CONDITIONS.into(), event.value()); errors.write().remove(CONDITIONS); }
                            }
                        }
                        p { id: "{hint_id}", class: "text-ui text-ink-soft", "Required for Maintain, Restrict and Resume." }
                        FieldError { name: CONDITIONS, errors, scope: scope.clone() }
                        TextField { name: REVIEW_CONDITION, fields, errors, scope: scope.clone(), multiline: true }
                        button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3",
                            if pending { "Stating judgment…" } else { "State judgment" }
                        }
                    }
                }
            }
        }
        if unknown {
            Recovery { id: recovery, wording: JUDGMENT_RECOVERY, pending,
                onretry: move |_| { let request = retry.write().recover(); if let Some(request) = request { send(request); } }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn statement(judge: &str, judgment: ExecutionJudgmentWire) -> JudgeStatementWire {
        JudgeStatementWire {
            judge: judge.into(),
            judgment,
            reason: format!("Reason of {judge}"),
            conditions: None,
            review_condition: format!("Review of {judge}"),
            topic_version: 7,
            stated_at_micros: 0,
        }
    }

    fn judge(handle: &str, owner: bool, related: bool) -> RequiredJudgeWire {
        RequiredJudgeWire {
            handle: handle.into(),
            owner,
            related,
            statement: None,
        }
    }

    fn execution(number: u64) -> ExecutionWire {
        ExecutionWire {
            number,
            version: 1,
            name: format!("Pilot {number}"),
            description: "Roll out\nto one team".into(),
            assignee: "tracer_observer".into(),
            registered_by: "tracer_observer".into(),
            registered_at_micros: 0,
            official_version: 1,
            reversibility: ReversibilityWire::Reversible,
            treated_as_irreversible: false,
            state: ExecutionStateWire::NotJudged,
            completed: false,
            progress: vec![],
            round: 1,
            round_status: RoundStatusWire::NotStated,
            pending_reason: None,
            judges: vec![
                judge("tracer_owner", true, true),
                judge("tracer_observer", false, true),
            ],
            held: vec![],
            viewer_may_record_progress: true,
            allowed_judgments: vec![
                ExecutionJudgmentWire::Maintain,
                ExecutionJudgmentWire::Restrict,
                ExecutionJudgmentWire::Stop,
            ],
            judgment_request: None,
        }
    }

    fn executions(list: Vec<ExecutionWire>) -> ExecutionsWire {
        ExecutionsWire {
            schema_version: 1,
            topic_version: 7,
            read_at_micros: 0,
            current_official_version: Some(1),
            viewer_may_register: true,
            assignable: vec!["tracer_observer".into(), "tracer_owner".into()],
            executions: list,
        }
    }

    #[component]
    fn Harness(data: ExecutionsWire) -> Element {
        rsx! { ExecutionRecords { topic_id: Uuid::from_u128(1), data, reload_generation: 0, oncommitted: |_| {} } }
    }

    fn render(data: ExecutionsWire) -> String {
        let mut dom = VirtualDom::new_with_props(Harness, HarnessProps { data });
        dom.rebuild_in_place();
        dioxus_ssr::render(&dom)
    }

    fn assert_quiet(html: &str) {
        assert!(!html.contains("<article"), "{html}");
        assert!(!html.contains("role=\"status\""), "{html}");
        assert!(!html.contains("role=\"alert\""), "{html}");
        for word in ["Agree", "Consensus", "Official content", "Officialized"] {
            assert!(!html.contains(word), "{word} in {html}");
        }
    }

    #[test]
    fn empty_state_offers_registration_only_to_related_members() {
        let html = render(executions(vec![]));
        assert!(html.contains("No executions recorded."));
        assert!(html.contains("<summary>Register execution</summary>"));
        assert!(html.contains("Links to official version 1."));
        assert!(html.contains("Unclassified (treated as irreversible)"));
        assert!(html.contains(">tracer_owner</option>"));
        assert_quiet(&html);

        let mut unofficial = executions(vec![]);
        unofficial.current_official_version = None;
        let html = render(unofficial);
        assert!(html.contains("Register executions after the decision is official."));
        assert!(!html.contains("Register execution<"));

        let mut unrelated = executions(vec![]);
        unrelated.viewer_may_register = false;
        unrelated.assignable = vec![];
        let html = render(unrelated);
        assert!(html.contains("Only related members can register executions."));
        assert!(!html.contains("<summary>Register execution</summary>"));
        assert!(!html.contains("<select"));
        assert_quiet(&html);
    }

    #[test]
    fn each_state_progress_and_reversibility_has_its_own_line() {
        for (state, attr, text) in [
            (ExecutionStateWire::NotJudged, "not_judged", "Execution state: Not judged"),
            (ExecutionStateWire::Maintained, "maintained", "Execution state: Maintained"),
            (ExecutionStateWire::Restricted, "restricted", "Execution state: Restricted. The conditions are in the judgment that holds."),
            (ExecutionStateWire::Stopped, "stopped", "Execution state: Stopped. Progress and completion are refused until every required judge states Resume."),
            (ExecutionStateWire::Resumed, "resumed", "Execution state: Resumed"),
            (ExecutionStateWire::Halted, "halted", "Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume."),
        ] {
            let mut record = execution(1);
            record.state = state;
            let html = render(executions(vec![record]));
            assert!(html.contains(&format!("id=\"execution-1\" data-execution-state=\"{attr}\"")), "{html}");
            assert!(html.contains(&format!("<p id=\"execution-1-state\">{text}</p>")), "{html}");
            assert_quiet(&html);
        }
        for (reversibility, text) in [
            (ReversibilityWire::Reversible, "Reversible"),
            (ReversibilityWire::Irreversible, "Irreversible"),
            (
                ReversibilityWire::Unclassified,
                "Unclassified — treated as irreversible",
            ),
        ] {
            let mut record = execution(1);
            record.reversibility = reversibility;
            let html = render(executions(vec![record]));
            assert!(
                html.contains(&format!("<p id=\"execution-1-reversibility\">{text}</p>")),
                "{html}"
            );
        }
        let mut record = execution(2);
        let html = render(executions(vec![record.clone()]));
        assert!(html.contains("<h3 class=\"font-semibold\">Execution 2: Pilot 2</h3>"));
        assert!(html.contains("Assignee: tracer_observer · Registered by tracer_observer · "));
        assert!(html.contains("<p id=\"execution-2-progress\">Progress: Not started</p>"));
        assert!(html.contains("<p id=\"execution-2-link\">Linked to official version 1.</p>"));
        record.progress.push(ExecutionProgressWire {
            note: "First team onboarded".into(),
            recorded_by: "tracer_owner".into(),
            recorded_at_micros: 0,
            completes: false,
        });
        let html = render(executions(vec![record.clone()]));
        assert!(html.contains("Progress: In progress"));
        assert!(
            html.contains("tracer_owner · 1970-01-01 00:00:00 UTC: First team onboarded"),
            "{html}"
        );
        record.progress.push(ExecutionProgressWire {
            note: "All teams onboarded".into(),
            recorded_by: "a former member".into(),
            recorded_at_micros: 0,
            completes: true,
        });
        record.completed = true;
        record.allowed_judgments = vec![];
        let html = render(executions(vec![record]));
        assert!(html.contains("Progress: Completed"));
        assert!(
            html.contains(
                "a former member · 1970-01-01 00:00:00 UTC: Completed — All teams onboarded"
            ),
            "{html}"
        );
        assert!(!html.contains("<summary>Record progress</summary>"));
        assert!(!html.contains("<summary>Record completion</summary>"));
        assert!(!html.contains("<summary>State judgment</summary>"));
        assert!(!html.contains("Only the topic owner and related members state judgments"));
    }

    #[test]
    fn a_changed_official_version_is_stated_beside_the_link() {
        let mut data = executions(vec![execution(1)]);
        data.current_official_version = Some(2);
        let html = render(data);
        assert!(html.contains("Linked to official version 1. The current official version is 2."));
    }

    #[test]
    fn judges_and_every_pending_reason_render_their_wording() {
        let mut record = execution(1);
        let html = render(executions(vec![record.clone()]));
        assert!(html.contains("<p id=\"execution-1-judgment\">No judgment recorded.</p>"));
        assert!(
            html.contains(
                "<li>tracer_owner (topic owner, related member) — not stated in this round</li>"
            ),
            "{html}"
        );
        assert!(
            html.contains("<li>tracer_observer (related member) — not stated in this round</li>")
        );

        record.round_status = RoundStatusWire::Pending;
        record.judges[0].statement = Some(statement("tracer_owner", ExecutionJudgmentWire::Stop));
        for (reason, text) in [
            (Some(PendingReasonWire::Missing), "Judgment pending: 1 of 2 required judges stated. A judgment holds only when every required judge states the same judgment."),
            (Some(PendingReasonWire::Differ), "Judgment pending: the required judges stated different judgments. A judgment holds only when every required judge states the same judgment."),
            (Some(PendingReasonWire::OwnerNotMember), "Judgment pending: the topic owner is not a current member, so no judgment can hold."),
            (Some(PendingReasonWire::TooFewJudges), "Judgment pending: a judgment needs the topic owner and at least one related member."),
            (Some(PendingReasonWire::JudgesChanged), "Judgment pending: the required judges changed. A required judge must state again for the judgment to hold."),
        ] {
            record.pending_reason = reason;
            let html = render(executions(vec![record.clone()]));
            assert!(html.contains(&format!("<p id=\"execution-1-judgment\">{text}</p>")), "{html}");
            assert!(html.contains("tracer_owner (topic owner, related member) — Stop: Reason of tracer_owner · Risk and conditions: None stated · Review when: Review of tracer_owner"), "{html}");
            assert_quiet(&html);
        }
        let mut owner_only = judge("tracer_owner", true, false);
        owner_only.statement = None;
        assert_eq!(
            judge_line(&owner_only),
            "tracer_owner (topic owner) — not stated in this round"
        );
    }

    #[test]
    fn a_holding_judgment_and_earlier_ones_render_with_their_statements() {
        let mut record = execution(1);
        record.state = ExecutionStateWire::Resumed;
        record.round = 3;
        let mut resumed = statement("tracer_owner", ExecutionJudgmentWire::Resume);
        resumed.conditions = Some("Only one team".into());
        record.held = vec![
            HeldJudgmentWire {
                round: 2,
                judgment: ExecutionJudgmentWire::Resume,
                topic_version: 9,
                held_at_micros: 0,
                statements: vec![
                    resumed,
                    statement("a former member", ExecutionJudgmentWire::Resume),
                ],
            },
            HeldJudgmentWire {
                round: 1,
                judgment: ExecutionJudgmentWire::Stop,
                topic_version: 8,
                held_at_micros: 0,
                statements: vec![],
            },
        ];
        let html = render(executions(vec![record.clone()]));
        assert!(!html.contains("id=\"execution-1-judgment\""), "{html}");
        assert!(html.contains("<div id=\"execution-1-held\"><p>Judgment holds: Resume. Every required judge stated Resume in round 2 at Topic v9.</p>"), "{html}");
        assert!(html.contains("<li>tracer_owner: Reason of tracer_owner · Risk and conditions: Only one team · Review when: Review of tracer_owner</li>"), "{html}");
        assert!(html.contains("<li>a former member: Reason of a former member"));
        assert!(html.contains("<summary>Earlier judgments</summary>"));
        assert!(html.contains("<li>Round 1: Stop at Topic v8</li>"));
        assert_quiet(&html);

        record.held.truncate(1);
        let html = render(executions(vec![record]));
        assert!(!html.contains("Earlier judgments"));
    }

    #[test]
    fn forms_follow_the_server_flags() {
        let html = render(executions(vec![execution(1)]));
        for summary in ["Record progress", "Record completion", "State judgment"] {
            assert!(
                html.contains(&format!("<summary>{summary}</summary>")),
                "{summary}"
            );
        }
        assert!(html.contains("Your judgment is visible to every topic member. It holds only when every required judge states the same judgment in this round."));
        assert!(html.contains("aria-describedby=\"execution-1-conditions-hint\""));
        assert!(html.contains("<p id=\"execution-1-conditions-hint\" class=\"text-ui text-ink-soft\">Required for Maintain, Restrict and Resume.</p>"));
        for value in ["maintain", "restrict", "stop"] {
            assert!(html.contains(&format!("value=\"{value}\"")), "{value}");
        }
        assert!(!html.contains("value=\"resume\""));
        assert!(!html.contains("checked"), "no judgment is preselected");

        let mut stopped = execution(1);
        stopped.state = ExecutionStateWire::Stopped;
        stopped.allowed_judgments =
            vec![ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume];
        let html = render(executions(vec![stopped]));
        assert!(!html.contains("<summary>Record progress</summary>"));
        assert!(!html.contains("<summary>Record completion</summary>"));
        assert!(html.contains("<summary>State judgment</summary>"));
        assert!(html.contains("value=\"stop\"") && html.contains("value=\"resume\""));
        assert!(!html.contains("value=\"maintain\"") && !html.contains("value=\"restrict\""));

        let mut observer = execution(1);
        observer.viewer_may_record_progress = false;
        observer.allowed_judgments = vec![];
        let html = render(executions(vec![observer]));
        assert!(html
            .contains("Only the topic owner and related members state judgments on executions."));
        assert!(!html.contains("<summary>State judgment</summary>"));
        assert!(!html.contains("<summary>Record progress</summary>"));
        assert!(!html.contains("type=\"radio\""));
        assert_quiet(&html);
    }

    fn request(effect: JudgmentRequestEffectWire, open: bool) -> ExecutionJudgmentRequestWire {
        ExecutionJudgmentRequestWire {
            reconsideration: 2,
            official_version: 1,
            effect,
            topic_version: 9,
            requested_at_micros: 0,
            reconsideration_open: open,
        }
    }

    fn halted(number: u64) -> ExecutionWire {
        let mut record = execution(number);
        record.reversibility = ReversibilityWire::Irreversible;
        record.treated_as_irreversible = true;
        record.state = ExecutionStateWire::Halted;
        record.round = 2;
        record.allowed_judgments = vec![ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume];
        record.judgment_request = Some(request(JudgmentRequestEffectWire::Halted, true));
        record
    }

    #[test]
    fn a_halted_execution_hides_progress_and_offers_only_stop_or_resume() {
        let html = render(executions(vec![halted(1)]));
        assert!(
            html.contains("id=\"execution-1\" data-execution-state=\"halted\" data-judgment-request=\"halted\""),
            "{html}"
        );
        assert!(html.contains("<p id=\"execution-1-state\">Execution state: Halted pending judgment. Progress and completion are refused until every required judge states the same judgment: Stop or Resume.</p>"), "{html}");
        assert!(html.contains("<p id=\"execution-1-request\">Judgment requested at Topic v9: official version 1 is under reconsideration (reconsideration 2). This execution is treated as irreversible, so it is halted until every required judge states the same judgment.</p>"), "{html}");
        // The request line follows the reversibility line, apart from the state line.
        let at = |id: &str| {
            html.find(&format!("id=\"{id}\""))
                .unwrap_or_else(|| panic!("{id} in {html}"))
        };
        assert!(at("execution-1-reversibility") < at("execution-1-request"));
        assert!(at("execution-1-request") < at("execution-1-state"));
        assert!(
            !html.contains("<summary>Record progress</summary>"),
            "{html}"
        );
        assert!(
            !html.contains("<summary>Record completion</summary>"),
            "{html}"
        );
        assert!(html.contains("<summary>State judgment</summary>"), "{html}");
        assert!(html.contains("value=\"stop\"") && html.contains("value=\"resume\""));
        assert!(!html.contains("value=\"maintain\"") && !html.contains("value=\"restrict\""));
        assert!(!html.contains("checked"), "no judgment is preselected");
        // The previous round's statements do not carry over.
        assert!(
            html.contains(
                "<li>tracer_owner (topic owner, related member) — not stated in this round</li>"
            ),
            "{html}"
        );
        assert!(
            html.contains("<p id=\"execution-1-judgment\">No judgment recorded.</p>"),
            "{html}"
        );
        assert_quiet(&html);
    }

    #[test]
    fn each_request_effect_and_reconsideration_state_has_its_own_line() {
        for (effect, open, attr, text) in [
            (JudgmentRequestEffectWire::Halted, true, "halted", "Judgment requested at Topic v9: official version 1 is under reconsideration (reconsideration 2). This execution is treated as irreversible, so it is halted until every required judge states the same judgment."),
            (JudgmentRequestEffectWire::Halted, false, "halted", "Judgment requested at Topic v9 for reconsideration 2 of official version 1. The reconsideration is closed, but this execution stays halted until every required judge states the same judgment."),
            (JudgmentRequestEffectWire::JudgmentNeeded, true, "judgment_needed", "Judgment needed since Topic v9: official version 1 is under reconsideration (reconsideration 2). This execution is reversible, so it may continue while every required judge states a judgment with its risk and conditions."),
            (JudgmentRequestEffectWire::JudgmentNeeded, false, "judgment_needed", "Judgment needed since Topic v9 for reconsideration 2 of official version 1. The reconsideration is closed; the judgment is still needed."),
        ] {
            let mut record = if effect == JudgmentRequestEffectWire::Halted {
                halted(1)
            } else {
                // A reversible execution keeps its state and may continue.
                let mut record = execution(1);
                record.state = ExecutionStateWire::Maintained;
                record.round = 2;
                record
            };
            record.judgment_request = Some(request(effect, open));
            let html = render(executions(vec![record]));
            assert!(html.contains(&format!("data-judgment-request=\"{attr}\"")), "{html}");
            assert!(html.contains(&format!("<p id=\"execution-1-request\">{text}</p>")), "{html}");
            assert_eq!(html.matches("id=\"execution-1-request\"").count(), 1, "{html}");
            let continues = effect == JudgmentRequestEffectWire::JudgmentNeeded;
            assert_eq!(html.contains("<summary>Record progress</summary>"), continues, "{html}");
            assert_eq!(html.contains("<summary>Record completion</summary>"), continues, "{html}");
            if continues {
                assert!(html.contains("<p id=\"execution-1-state\">Execution state: Maintained</p>"), "{html}");
                assert!(html.contains("data-execution-state=\"maintained\""), "{html}");
            }
            assert_quiet(&html);
        }
    }

    #[test]
    fn without_an_open_request_the_record_renders_as_before() {
        let html = render(executions(vec![execution(1)]));
        assert!(!html.contains("data-judgment-request"), "{html}");
        assert!(!html.contains("id=\"execution-1-request\""), "{html}");
        assert!(!html.contains("Judgment requested") && !html.contains("Judgment needed"));

        // A completed execution never shows a request, whatever the read says.
        let mut completed = halted(1);
        completed.state = ExecutionStateWire::NotJudged;
        completed.completed = true;
        completed.allowed_judgments = vec![];
        completed.progress.push(ExecutionProgressWire {
            note: "All teams onboarded".into(),
            recorded_by: "tracer_observer".into(),
            recorded_at_micros: 0,
            completes: true,
        });
        let html = render(executions(vec![completed, execution(2)]));
        assert!(
            html.contains("<p id=\"execution-1-progress\">Progress: Completed</p>"),
            "{html}"
        );
        assert!(!html.contains("data-judgment-request"), "{html}");
        assert!(!html.contains("id=\"execution-1-request\""), "{html}");
        assert!(!html.contains("Judgment requested"), "{html}");
        assert_quiet(&html);
    }

    fn fields(entries: &[(&str, &str)]) -> Fields {
        entries
            .iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect()
    }

    #[test]
    fn registration_validation_matches_the_server() {
        let errors = validate_register(&Fields::new()).unwrap_err();
        assert_eq!(
            errors,
            fields(&[
                (NAME, "Name the execution."),
                (DESCRIPTION, "Describe the execution."),
                (ASSIGNEE, "Choose a related member as the assignee."),
                (
                    REVERSIBILITY,
                    "Choose whether the execution can be reversed."
                ),
            ])
        );
        let long_name = "n".repeat(121);
        let long_description = "d".repeat(2001);
        let errors = validate_register(&fields(&[
            (NAME, long_name.as_str()),
            (DESCRIPTION, long_description.as_str()),
            (ASSIGNEE, "tracer_owner"),
            (REVERSIBILITY, "unclassified"),
        ]))
        .unwrap_err();
        assert_eq!(
            errors[NAME],
            "Keep the execution name to 120 characters or fewer."
        );
        assert_eq!(
            errors[DESCRIPTION],
            "Keep the description to 2000 characters or fewer."
        );
        let errors = validate_register(&fields(&[
            (NAME, "Pilot\nrollout"),
            (DESCRIPTION, "Bell\u{7}"),
            (ASSIGNEE, "  "),
            (REVERSIBILITY, "reversible"),
        ]))
        .unwrap_err();
        assert_eq!(errors[NAME], "Keep the execution name on one line.");
        assert_eq!(
            errors[DESCRIPTION],
            "Remove control characters from the description."
        );
        assert_eq!(errors[ASSIGNEE], "Choose a related member as the assignee.");
        let exact_name = "n".repeat(120);
        let exact_description = format!("{}\n{}", "d".repeat(1000), "d".repeat(999));
        let padded_name = format!("  {exact_name}  ");
        assert_eq!(
            validate_register(&fields(&[
                (NAME, padded_name.as_str()),
                (DESCRIPTION, exact_description.as_str()),
                (ASSIGNEE, " tracer_owner "),
                (REVERSIBILITY, "irreversible"),
            ])),
            Ok(RegisterInput {
                name: exact_name,
                description: exact_description,
                assignee: "tracer_owner".into(),
                reversibility: ReversibilityWire::Irreversible,
            })
        );
    }

    #[test]
    fn note_validation_matches_the_server() {
        assert_eq!(
            validate_note(&Fields::new(), false).unwrap_err()[PROGRESS_NOTE],
            "Write a progress note."
        );
        assert_eq!(
            validate_note(&Fields::new(), true).unwrap_err()[COMPLETION_NOTE],
            "Write a completion note."
        );
        assert_eq!(
            validate_note(&fields(&[(PROGRESS_NOTE, "tab\there")]), false).unwrap_err()
                [PROGRESS_NOTE],
            "Remove control characters from the note."
        );
        let long = "x".repeat(1001);
        assert_eq!(
            validate_note(&fields(&[(COMPLETION_NOTE, long.as_str())]), true).unwrap_err()
                [COMPLETION_NOTE],
            "Keep the note to 1000 characters or fewer."
        );
        assert_eq!(
            validate_note(&fields(&[(PROGRESS_NOTE, " line\nline ")]), false),
            Ok("line\nline".into())
        );
    }

    #[test]
    fn judgment_validation_matches_the_server() {
        let all = [
            ExecutionJudgmentWire::Maintain,
            ExecutionJudgmentWire::Restrict,
            ExecutionJudgmentWire::Stop,
        ];
        let errors = validate_judgment(&Fields::new(), &all).unwrap_err();
        assert_eq!(
            errors,
            fields(&[
                (JUDGMENT, "Choose a judgment."),
                (REASON, "Give a reason for your judgment."),
                (
                    REVIEW_CONDITION,
                    "State when this judgment should be reviewed."
                ),
            ])
        );
        for value in ["maintain", "restrict"] {
            let errors = validate_judgment(
                &fields(&[(JUDGMENT, value), (REASON, "r"), (REVIEW_CONDITION, "w")]),
                &all,
            )
            .unwrap_err();
            assert_eq!(errors, fields(&[(CONDITIONS, CONDITIONS_REQUIRED)]));
        }
        let resume = [ExecutionJudgmentWire::Stop, ExecutionJudgmentWire::Resume];
        let errors = validate_judgment(
            &fields(&[(JUDGMENT, "resume"), (REASON, "r"), (REVIEW_CONDITION, "w")]),
            &resume,
        )
        .unwrap_err();
        assert_eq!(errors, fields(&[(CONDITIONS, CONDITIONS_REQUIRED)]));
        assert_eq!(
            validate_judgment(
                &fields(&[
                    (JUDGMENT, "stop"),
                    (REASON, " r "),
                    (CONDITIONS, "  "),
                    (REVIEW_CONDITION, "w")
                ]),
                &all
            ),
            Ok(JudgmentInput {
                judgment: ExecutionJudgmentWire::Stop,
                reason: "r".into(),
                conditions: None,
                review_condition: "w".into(),
            })
        );
        // A judgment the server no longer allows is not sent.
        let errors = validate_judgment(
            &fields(&[
                (JUDGMENT, "maintain"),
                (REASON, "r"),
                (CONDITIONS, "c"),
                (REVIEW_CONDITION, "w"),
            ]),
            &resume,
        )
        .unwrap_err();
        assert_eq!(errors, fields(&[(JUDGMENT, "Choose a judgment.")]));
        let long_reason = "r".repeat(1001);
        let long_conditions = "c".repeat(1001);
        let long_review = "w".repeat(501);
        let errors = validate_judgment(
            &fields(&[
                (JUDGMENT, "maintain"),
                (REASON, long_reason.as_str()),
                (CONDITIONS, long_conditions.as_str()),
                (REVIEW_CONDITION, long_review.as_str()),
            ]),
            &all,
        )
        .unwrap_err();
        assert_eq!(
            errors,
            fields(&[
                (REASON, "Keep the reason to 1000 characters or fewer."),
                (
                    CONDITIONS,
                    "Keep the risk and conditions to 1000 characters or fewer."
                ),
                (
                    REVIEW_CONDITION,
                    "Keep the review condition to 500 characters or fewer."
                ),
            ])
        );
        let errors = validate_judgment(
            &fields(&[
                (JUDGMENT, "maintain"),
                (REASON, "a\u{1b}"),
                (CONDITIONS, "b\u{0}"),
                (REVIEW_CONDITION, "c\rd"),
            ]),
            &all,
        )
        .unwrap_err();
        assert_eq!(
            errors,
            fields(&[
                (REASON, "Remove control characters from the reason."),
                (
                    CONDITIONS,
                    "Remove control characters from the risk and conditions."
                ),
                (
                    REVIEW_CONDITION,
                    "Remove control characters from the review condition."
                ),
            ])
        );
    }

    #[test]
    fn the_same_input_keeps_its_command_id_until_it_changes() {
        let candidate = RecordExecutionProgressWire {
            command_id: Uuid::nil(),
            topic_id: Uuid::from_u128(1),
            number: 1,
            version: 2,
            note: "Note".into(),
            completes: false,
        };
        let first = retained(None, candidate.clone());
        assert_ne!(first.command_id, Uuid::nil());
        assert_eq!(retained(Some(first.clone()), candidate.clone()), first);
        let changed = retained(
            Some(first.clone()),
            RecordExecutionProgressWire {
                note: "Other".into(),
                ..candidate
            },
        );
        assert_ne!(changed.command_id, first.command_id);
        assert_eq!(changed.note, "Other");
    }

    #[test]
    fn failures_keep_the_server_wording_except_conflicts_and_unknown_outcomes() {
        let stopped = "This execution is stopped. Progress and completion are recorded again only after every required judge states Resume.";
        for (message, expected) in [
            (CONFLICT, Failure::Conflict),
            ("not found", Failure::Rejected("Topic unavailable".into())),
            ("Topic workbench unavailable", Failure::Unknown),
            ("unavailable", Failure::Unknown),
            (stopped, Failure::Rejected(stopped.into())),
            (
                "Only related members can register executions.",
                Failure::Rejected("Only related members can register executions.".into()),
            ),
        ] {
            assert_eq!(failure(&ServerFnError::new(message)), expected, "{message}");
        }
        assert_eq!(
            failure(&ServerFnError::Request(
                dioxus::fullstack::RequestError::Request("offline".into())
            )),
            Failure::Unknown
        );
        assert_eq!(
            CONFLICT_TEXT,
            "Not recorded: the topic or this execution changed. Reload executions and try again."
        );
    }

    fn progress_request(note: &str, version: u64) -> RecordExecutionProgressWire {
        RecordExecutionProgressWire {
            command_id: Uuid::nil(),
            topic_id: Uuid::from_u128(1),
            number: 1,
            version,
            note: note.into(),
            completes: true,
        }
    }

    #[test]
    fn an_unknown_outcome_keeps_its_exact_request_across_reloads_until_confirmed() {
        let mut retry = Retry::<RecordExecutionProgressWire>::new();
        retry.drafting(2);
        retry.drafting(3);
        let sent = retry
            .submit(4, |version| progress_request("Done", version))
            .expect("a first submission is sent");
        assert_ne!(sent.command_id, Uuid::nil());
        assert_eq!(sent.version, 2, "the drafted version is sent");

        // In flight: a reload keeps it and nothing else can be sent.
        retry.reloaded();
        assert_eq!(retry.request.as_ref(), Some(&sent));
        assert!(retry.pending);
        assert_eq!(
            retry.submit(4, |version| progress_request("Done", version)),
            None
        );
        assert_eq!(retry.recover(), None, "nothing to confirm while in flight");

        // A lost response: reloads keep the exact request and the drafted version.
        retry.failed(&Failure::Unknown);
        retry.reloaded();
        retry.reloaded();
        assert!(retry.unknown && !retry.pending && !retry.conflicted);
        assert_eq!(retry.request.as_ref(), Some(&sent));
        assert_eq!(retry.draft, Some(2));
        // The new-command form cannot replace it, with the same or other input.
        assert_eq!(
            retry.submit(5, |version| progress_request("Done", version)),
            None
        );
        assert_eq!(
            retry.submit(5, |version| progress_request("Other", version)),
            None
        );
        assert_eq!(retry.request.as_ref(), Some(&sent));

        // Confirmation sends that exact request once at a time.
        assert_eq!(retry.recover(), Some(sent.clone()));
        assert!(retry.pending && retry.unknown);
        assert_eq!(retry.recover(), None);
        retry.reloaded();
        assert_eq!(retry.request.as_ref(), Some(&sent));
        // Still unknown: confirm again with the same request.
        retry.failed(&Failure::Unknown);
        assert_eq!(retry.recover(), Some(sent));
        retry.succeeded();
        assert_eq!(retry, Retry::new());
    }

    #[test]
    fn a_halt_does_not_drop_or_rewrite_a_retained_request() {
        // Progress sent before the halt: its response is lost, the read then
        // shows the execution halted and hides the form. Confirmation resends
        // the exact request; the server's refusal is definitive and shown in
        // its own wording.
        let halted_text = "This execution is halted pending a joint judgment. Progress and completion are recorded again only after every required judge states Resume.";
        let mut retry = Retry::<RecordExecutionProgressWire>::new();
        let sent = retry
            .submit(2, |version| progress_request("Done", version))
            .expect("sent");
        retry.failed(&Failure::Unknown);
        retry.reloaded();
        assert_eq!(retry.recover(), Some(sent.clone()));
        let refused = failure(&ServerFnError::new(halted_text));
        assert_eq!(refused, Failure::Rejected(halted_text.into()));
        retry.failed(&refused);
        assert!(!retry.unknown && !retry.conflicted && !retry.pending);
        assert_eq!(retry.request.as_ref(), Some(&sent));

        // A judgment sent before the halt keeps its exact judgment even though
        // the server now allows only Stop or Resume: recovery never re-validates
        // or rewrites it.
        let mut judgment = Retry::<StateExecutionJudgmentWire>::new();
        let maintain = judgment
            .submit(3, |version| StateExecutionJudgmentWire {
                command_id: Uuid::nil(),
                topic_id: Uuid::from_u128(1),
                number: 1,
                version,
                judgment: ExecutionJudgmentWire::Maintain,
                reason: "r".into(),
                conditions: Some("c".into()),
                review_condition: "w".into(),
            })
            .expect("sent");
        judgment.failed(&Failure::Unknown);
        judgment.reloaded();
        judgment.reloaded();
        assert_eq!(judgment.recover(), Some(maintain.clone()));
        let needs = "A halted execution can only be stopped or resumed.";
        assert_eq!(
            failure(&ServerFnError::new(needs)),
            Failure::Rejected(needs.into())
        );
        // A conflict (the halt changed the execution's version) ends it only on
        // the explicit reload.
        judgment.failed(&Failure::Conflict);
        assert_eq!(judgment.request.as_ref(), Some(&maintain));
        judgment.reloaded();
        assert_eq!(judgment, Retry::new());
    }

    #[test]
    fn only_a_conflict_lets_a_reload_start_a_new_command() {
        let mut retry = Retry::<RecordExecutionProgressWire>::new();
        let first = retry
            .submit(2, |version| progress_request("Done", version))
            .expect("sent");

        // A definitive rejection keeps the command: the same input reuses it.
        retry.failed(&Failure::Rejected("This execution is stopped.".into()));
        assert!(!retry.unknown && !retry.conflicted);
        assert_eq!(
            retry.recover(),
            None,
            "a definitive failure needs no confirmation"
        );
        retry.reloaded();
        assert_eq!(retry.draft, Some(2));
        let again = retry
            .submit(4, |version| progress_request("Done", version))
            .expect("sent");
        assert_eq!(again, first);

        // A conflict keeps it until the explicit reload.
        retry.failed(&Failure::Conflict);
        assert!(retry.conflicted && !retry.unknown);
        let before_reload = retry
            .submit(4, |version| progress_request("Done", version))
            .expect("sent");
        assert_eq!(before_reload, first);
        assert!(!retry.conflicted, "a new submission settles anew");
        retry.failed(&Failure::Conflict);
        retry.reloaded();
        assert_eq!(retry, Retry::new());
        let fresh = retry
            .submit(4, |version| progress_request("Done", version))
            .expect("sent");
        assert_ne!(fresh.command_id, first.command_id);
        assert_eq!(
            fresh.version, 4,
            "the next command is at the current version"
        );

        // A confirmation that conflicts was not recorded: it ends the recovery.
        retry.failed(&Failure::Unknown);
        assert_eq!(retry.recover(), Some(fresh.clone()));
        retry.failed(&Failure::Conflict);
        assert!(!retry.unknown && retry.conflicted);
        assert_eq!(retry.request.as_ref(), Some(&fresh));
        retry.reloaded();
        assert_eq!(retry, Retry::new());
    }

    /// The test's handles on a live `use_retry` and its reload generation.
    #[derive(Clone, Copy)]
    struct RetryProbe {
        generation: Signal<u64>,
        retry: Signal<Option<Signal<Retry<RecordExecutionProgressWire>>>>,
    }

    #[component]
    fn RetryHarness() -> Element {
        let probe = use_context::<RetryProbe>();
        rsx! { RetryOwner { reload_generation: (probe.generation)() } }
    }

    #[component]
    fn RetryOwner(reload_generation: u64) -> Element {
        let mut probe = use_context::<RetryProbe>();
        let retry = use_retry::<RecordExecutionProgressWire>(reload_generation);
        use_effect(move || probe.retry.set(Some(retry)));
        rsx! {}
    }

    fn settle_dom(dom: &mut VirtualDom) {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
    }

    #[test]
    fn an_explicit_reload_forgets_only_a_conflicted_command() {
        let mut dom = VirtualDom::new(RetryHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || RetryProbe {
            generation: Signal::new(0),
            retry: Signal::new(None),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        settle_dom(&mut dom);
        let mut retry = dom
            .in_runtime(|| *probe.retry.peek())
            .expect("the owner is mounted");
        let reload = |dom: &mut VirtualDom| {
            dom.in_runtime(|| {
                let mut generation = probe.generation;
                let next = *generation.peek() + 1;
                generation.set(next);
            });
            settle_dom(dom);
        };

        let sent = dom.in_runtime(|| {
            retry
                .write()
                .submit(2, |version| progress_request("Done", version))
        });
        assert!(sent.is_some());
        reload(&mut dom);
        assert_eq!(
            dom.in_runtime(|| *probe.retry.peek()),
            Some(retry),
            "the owner stays mounted across reloads"
        );
        dom.in_runtime(|| {
            assert_eq!(retry.peek().request, sent, "an in-flight request survives");
            retry.write().failed(&Failure::Unknown);
        });
        reload(&mut dom);
        dom.in_runtime(|| {
            assert!(retry.peek().unknown);
            assert_eq!(retry.peek().request, sent, "an unknown outcome survives");
            assert_eq!(retry.write().recover(), sent);
            retry.write().failed(&Failure::Conflict);
        });
        reload(&mut dom);
        dom.in_runtime(|| assert_eq!(*retry.peek(), Retry::new()));
    }

    #[component]
    fn RecoveryHarness(id: String, wording: RecoveryWording, pending: bool) -> Element {
        rsx! { Recovery { id, wording, pending, onretry: move |_| {} } }
    }

    #[test]
    fn recovery_names_the_command_and_reuses_its_request() {
        for (id, wording, label, busy) in [
            (
                "execution-register-recovery",
                REGISTER_RECOVERY,
                "Register again to confirm",
                "Confirming registration…",
            ),
            (
                "execution-1-record-progress-recovery",
                PROGRESS_RECOVERY,
                "Record progress again to confirm",
                "Confirming progress…",
            ),
            (
                "execution-1-record-completion-recovery",
                COMPLETION_RECOVERY,
                "Record completion again to confirm",
                "Confirming completion…",
            ),
            (
                "execution-1-state-judgment-recovery",
                JUDGMENT_RECOVERY,
                "State judgment again to confirm",
                "Confirming judgment…",
            ),
        ] {
            assert!(wording.reason.starts_with("Outcome unknown: "));
            assert!(wording.reason.ends_with("; the same request is reused."));
            for pending in [false, true] {
                let mut dom = VirtualDom::new_with_props(
                    RecoveryHarness,
                    RecoveryHarnessProps {
                        id: id.into(),
                        wording,
                        pending,
                    },
                );
                dom.rebuild_in_place();
                let html = dioxus_ssr::render(&dom);
                assert!(html.contains(&format!("id=\"{id}-reason\"")), "{html}");
                assert!(html.contains("role=\"alert\""), "{html}");
                assert!(html.contains(&format!(">{}</p>", wording.reason)), "{html}");
                assert!(html.contains(&format!("id=\"{id}\"")), "{html}");
                assert!(
                    html.contains(&format!("aria-describedby=\"{id}-reason\"")),
                    "{html}"
                );
                assert_eq!(html.contains("disabled"), pending, "{html}");
                assert!(html.contains(if pending { busy } else { label }), "{html}");
                assert_eq!(html.matches("<button").count(), 1);
                assert!(!html.contains("<form"), "{html}");
            }
        }
    }
}
