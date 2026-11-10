// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-09 impact review: changes with a recorded cause in one topic, newest
//! first, each followed by what it affects.
//!
//! Every member reads the same rows; only `my_understanding` (the viewer's own
//! check) differs. The only identifiers are `claim_id` and the `material_id`
//! of a cause the viewer may see. Members appear as handles, former members as
//! `a former member`. Optional fields always serialize (as `null`) so the key
//! set of every type is fixed; only the reconsideration additions, an
//! execution's judgment request, a row's participation objection number, a
//! row's client statement and a row's client review response are omitted
//! when absent, so a topic without them keeps its earlier bytes. The
//! participation scope (`scope`) is always present.
use ideapot_kernel::Uuid;
use serde::{Deserialize, Serialize};

use crate::artifact::ArtifactImpactWire;
use crate::{
    ClientChannelWire, ClientContextTargetWire, ClientReviewOutcomeWire, ClientStatementKindWire,
    ClientWordingWire, ExecutionJudgmentRequestWire, ExecutionJudgmentWire, ExecutionStateWire,
    ParticipationScopeWire, ReconsiderationWire, ReversibilityWire, RoundStatusWire,
};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactReviewWire {
    pub schema_version: u32,
    pub topic_version: u64,
    pub read_at_micros: i64,
    /// Present exactly when `changes` is not empty.
    pub current: Option<ImpactCurrentWire>,
    /// Newest first (descending `topic_version`).
    pub changes: Vec<ImpactChangeWire>,
    /// Reconsiderations of the topic's official versions, newest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reconsiderations: Vec<ReconsiderationWire>,
    /// The participation scope and its objections; always present.
    pub scope: ParticipationScopeWire,
    /// Set when the generated drafts' impacts could not be assessed for
    /// this read: S-09 then says so instead of listing none. Omitted when
    /// false, so a read without it keeps its earlier bytes.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub generated_drafts_unavailable: bool,
}

/// The decision state now: the new agreement and the current official version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactCurrentWire {
    pub agreement: Option<ImpactAgreementWire>,
    pub official: Option<ImpactOfficialRecordWire>,
}

/// The consensus on one wording at one topic version, recomputed from the
/// ledger. `agreed_by` is empty unless `outcome` is `agreement`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactAgreementWire {
    pub wording_version: u64,
    pub topic_version: u64,
    pub outcome: ImpactAgreementOutcomeWire,
    pub related: u64,
    pub agree: u64,
    pub agreed_by: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactAgreementOutcomeWire {
    Agreement,
    NoAgreement,
    TooFewRelatedMembers,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactOfficialRecordWire {
    pub official_version: u64,
    pub wording_version: u64,
    pub topic_version: u64,
}

/// One source event and everything it affects. `topic_version` is the first
/// of `topic_versions` and keys the row (`impact-change-v{topic_version}`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactChangeWire {
    pub topic_version: u64,
    pub topic_versions: Vec<u64>,
    pub recorded_at_micros: i64,
    pub kinds: Vec<ImpactCauseKindWire>,
    /// One sentence per cause, in cause order.
    pub causes: Vec<String>,
    pub reason: Option<String>,
    pub changed_by: Option<String>,
    /// Only when the cause's material is visible to the viewer.
    pub material_id: Option<Uuid>,
    pub claims: Vec<ImpactClaimWire>,
    pub objections: Vec<ImpactObjectionWire>,
    /// The viewer's own understanding check only; never another member's.
    pub my_understanding: Option<ImpactUnderstandingWire>,
    pub decision: Option<ImpactDecisionWire>,
    pub official: Option<ImpactOfficialWire>,
    pub executions: Vec<ImpactExecutionWire>,
    pub artifacts: Vec<ImpactArtifactWire>,
    pub people: Vec<ImpactPersonWire>,
    /// The participation objection whose acceptance is this row's cause;
    /// omitted otherwise so other rows keep their earlier bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scope_objection: Option<u64>,
    /// The client statement that is this row's cause; omitted otherwise so
    /// other rows keep their earlier bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_statement: Option<ImpactClientStatementWire>,
    /// The client review response that is this row's cause; omitted
    /// otherwise so other rows keep their earlier bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub client_review: Option<ImpactClientReviewWire>,
    /// The concept meaning correction that is this row's cause; omitted
    /// otherwise so other rows keep their earlier bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub concept_correction: Option<ImpactConceptCorrectionWire>,
    /// The generated drafts (of any kind) parts this change reaches (S-10), derived on
    /// read; omitted when none so other rows keep their earlier bytes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub generated_drafts: Vec<ArtifactImpactWire>,
}

/// The concept meaning correction that is a row's cause: the meaning's public
/// numbers and the versions it moved between, and what the recorded links
/// that were active just before it reached besides claims (the row's own
/// `claims` list the linked claims). The linked decision wording and official
/// versions, the linked claims' states and the meaning's text stay on S-06.
/// Addressed by numbers only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactConceptCorrectionWire {
    pub concept: u64,
    pub meaning: u64,
    pub previous_version: u64,
    pub version: u64,
    /// The client statements the recorded links reached, `(number, version)`
    /// ascending.
    pub statements: Vec<ImpactCorrectedStatementWire>,
    /// The meanings that depend on the corrected one (one step, shown for
    /// information only), `(concept, meaning)` ascending.
    pub dependent_meanings: Vec<ImpactDependentMeaningWire>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactCorrectedStatementWire {
    pub statement: u64,
    pub version: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactDependentMeaningWire {
    pub concept: u64,
    pub meaning: u64,
}

/// The client review response that is a row's cause: what the client said
/// about one relayed official version, verbatim, where it came from and
/// what was marked, each target at its marked version. Addressed by review,
/// relay and official version number only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactClientReviewWire {
    pub review: u64,
    pub result_relay: u64,
    pub official_version: u64,
    pub outcome: ClientReviewOutcomeWire,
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
    /// Claims in record order, then invariants, then the decision.
    pub targets: Vec<ClientContextTargetWire>,
}

/// The client statement that is a row's cause: the client's words verbatim
/// at the time of the cause, where they came from and what was marked, each
/// target at its marked version, and for a correction or a supersession what
/// it revised. Addressed by statement and question number only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactClientStatementWire {
    pub statement: u64,
    pub kind: ClientStatementKindWire,
    /// The question an answer answers; `null` for an opinion.
    pub question: Option<u64>,
    pub quote: String,
    /// Who said it on the client side (display text).
    pub speaker: String,
    pub channel: ClientChannelWire,
    /// UTC midnight of the day the client said it.
    pub source_time_micros: i64,
    /// The recorder's handle.
    pub recorder: String,
    /// The topic version the statement was recorded at.
    pub topic_version: u64,
    pub recorded_at_micros: i64,
    /// Claims in record order, then invariants, then the decision.
    pub targets: Vec<ClientContextTargetWire>,
    /// What a correction or a supersession revised; omitted for a recorded
    /// statement so other rows keep their earlier bytes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub revision: Option<ImpactClientRevisionWire>,
}

/// How the row's cause revised an earlier client statement.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactClientRevisionWire {
    /// A transcription error corrected to wording `version`; `previous` is
    /// the wording it replaced.
    Corrected {
        version: u64,
        reason: String,
        /// The corrector's handle.
        corrected_by: String,
        corrected_at_micros: i64,
        previous: ClientWordingWire,
    },
    /// What the client said later instead of statement `statement`;
    /// `previous` is that statement's wording when it was superseded.
    Supersedes {
        statement: u64,
        previous: ClientWordingWire,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactCauseKindWire {
    MaterialRevised,
    MaterialWithdrawn,
    MaterialAccessLost,
    ClaimCorrected,
    InvariantRevised,
    PremiseChanged,
    ParticipationScopeAccepted,
    ClientStatementRecorded,
    ClientReviewRecorded,
    /// A concept meaning that a recorded link ties to the decision context
    /// was corrected.
    ConceptCorrected,
    /// A cause the viewer cannot verify; it carries no detail.
    Unverified,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactClaimWire {
    pub claim_id: Uuid,
    pub claim: String,
    pub state: String,
    pub previous_state: Option<String>,
    pub role: ImpactClaimRoleWire,
    pub review: ImpactClaimReviewWire,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactClaimRoleWire {
    CitesSource,
    Corrected,
    DependsOnCorrected,
    Premise,
    PremiseChain,
    /// A claim the client statement of the row was marked as changing.
    ChangedByClientStatement,
    /// A claim interpreting the client statement the row corrected or
    /// superseded.
    InterpretsClientStatement,
    /// A claim the client review response of the row was marked as
    /// changing.
    ChangedByClientReview,
    /// A claim an active link tied to the earlier version of the concept
    /// meaning the row's correction changed.
    LinkedToCorrectedMeaning,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactClaimReviewWire {
    ReviewNeeded,
    ReviewedSince,
    NotApplicable,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactObjectionWire {
    pub claim_id: Uuid,
    pub claim: String,
    pub raised_by: String,
    pub reason: String,
    pub status: ImpactObjectionStatusWire,
    pub resolution: Option<ImpactResolutionWire>,
    pub made_this_change: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ImpactObjectionStatusWire {
    Reviewing,
    Accepted,
    Unresolved,
    Rejected,
}

/// The last resolution of an objection; `status` is never `reviewing`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactResolutionWire {
    pub status: ImpactObjectionStatusWire,
    pub resolved_by: String,
    pub reason: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactUnderstandingWire {
    pub checked_at_topic_version: u64,
    pub checked_again_at_topic_version: Option<u64>,
}

/// The decision wording current just before the change. `determined` only
/// when a verified premise change of the same source reaches that wording.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactDecisionWire {
    pub wording_version: u64,
    pub determined: bool,
    pub premise_changes: Vec<String>,
    pub chain: Vec<String>,
    pub before: ImpactAgreementWire,
}

/// The official record current just before the change, and where it stands now.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactOfficialWire {
    pub official_version: u64,
    pub wording_version: u64,
    pub topic_version: u64,
    pub current: bool,
    pub replaced_by: Option<u64>,
    pub determined: bool,
    /// The reconsideration whose causes include this change.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reconsideration: Option<ImpactReconsiderationWire>,
}

/// Joins an S-09 row to a reconsideration, by number only.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactReconsiderationWire {
    pub reconsideration: u64,
    /// True when this change opened it; false when it was added while open.
    pub opened_by_this_change: bool,
}

/// An execution linked to the affected official version, read only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactExecutionWire {
    pub number: u64,
    pub name: String,
    pub assignee: String,
    pub state: ExecutionStateWire,
    pub reversibility: ReversibilityWire,
    pub treated_as_irreversible: bool,
    pub round_status: RoundStatusWire,
    pub held: Option<ExecutionJudgmentWire>,
    pub completed: bool,
    /// The execution's open judgment request, as on S-02; omitted when none.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub judgment_request: Option<ExecutionJudgmentRequestWire>,
}

/// A linked artifact marked affected; addressed by its per-topic link number.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactArtifactWire {
    pub number: u64,
    pub artifact_version: u32,
}

/// A current member affected by the change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ImpactPersonWire {
    pub handle: String,
    pub owner: bool,
    pub related: bool,
    pub assignee_of: Vec<u64>,
}
