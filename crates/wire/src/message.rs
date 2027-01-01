//! Versioned refusal codes carried in the `data` field of the Dioxus
//! server-function error payload (`{message, code, data}`) and in the one HTTP
//! error envelope. The vocabulary is closed: a refusal is a [`MessageCodeWire`]
//! with typed arguments, never a sentence. The UI maps a code to a catalog
//! sentence; a code this build does not know decodes to `None` and the UI says
//! its generic refusal.

use serde::{Deserialize, Serialize};

use crate::WIRE_SCHEMA_VERSION;

/// The input a refusal is about, for the refusal codes every form field shares
/// (`Required`, `Choose`, `TooLong`, ...). The first variant is the default
/// only so a sample of every code can be built.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum RefusalFieldWire {
    #[default]
    Purpose,
    ChangeReason,
    Reason,
    InvariantStatement,
    InvariantSource,
    InvariantApplicability,
    MarkdownFile,
    MaterialFile,
    Interpretation,
    Position,
    MaterialTitle,
    Audience,
    VersionReason,
    MaterialInput,
    OfflineKind,
    ParticipationContext,
    DirectQuote,
    RecorderInterpretation,
    MissingReason,
    ClaimBody,
    ContributionForm,
    VerificationState,
    ConfirmationCondition,
    ReviewResult,
    ReadableEvidence,
    ObjectionReason,
    Resolution,
    TargetCitedEvidence,
    RelationKind,
    ToClaim,
    ClientStatements,
    KeyQuestion,
    AlignmentReason,
    StancePosition,
    StatementPosition,
    Visibility,
    ReasonVisibility,
    DecisionWording,
    RevisionReason,
    Premises,
    Term,
    Meaning,
    CorrectionReason,
    Sources,
    ConceptTo,
    ConceptCondition,
    ConceptChangeReason,
    ObjectionImpact,
    ObjectionParticipationReason,
    ObjectionJudgeReason,
    ExecutionName,
    ExecutionDescription,
    ExecutionAssignee,
    ExecutionProgressNote,
    ExecutionCompletionNote,
    ExecutionJudgment,
    ExecutionReason,
    ExecutionConditions,
    ExecutionReviewCondition,
    ReconsiderationReason,
    DraftKind,
    HandoffTarget,
    HandoffPurpose,
    HandoffItems,
    DeliveryDate,
    DeliveryConfirmation,
    ClientQuestion,
    ClientQuote,
    ClientSpeaker,
    ClientChannel,
    ClientSaidOn,
    ClientChanges,
    ClientCorrectionReason,
    ClientRelayedOn,
    ClientNoResponseReason,
    ClientCheckedOn,
    ClientOutcome,
    ClientConditions,
    ClientEvidence,
    ClientReviewReason,
    WorkspaceAudience,
    TopicAudience,
    OnlineSource,
    OnlineAddress,
    GitSource,
    GitRepository,
    GitPath,
    GitRefKind,
    GitRef,
    ConversationSource,
    ConversationChannel,
    ConversationUnit,
    ConversationLink,
    ConversationWindow,
    Question,
    Answer,
    ProposalSelection,
    Areas,
    DraftMaterials,
    ShareItems,
    AttentionItem,
}

/// An argument's value in [`MessageCodeWire::SAMPLES`]; `Default::default` is
/// not callable in a constant.
trait Sample {
    const SAMPLE: Self;
}

impl Sample for u64 {
    const SAMPLE: Self = 0;
}

impl Sample for RefusalFieldWire {
    const SAMPLE: Self = Self::Purpose;
}

impl Sample for OriginalKindWire {
    const SAMPLE: Self = Self::Pdf;
}

impl Sample for DraftKindWire {
    const SAMPLE: Self = Self::Prd;
}

impl Sample for ConnectorIssueWire {
    const SAMPLE: Self = Self::TimedOut;
}

impl Sample for DataApprovalPartWire {
    const SAMPLE: Self = Self::Provider;
}

/// Why a source could not be fetched, the closed reason a refetch refusal
/// names. Mirrors the connector's recorded issues; never a provider's text.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ConnectorIssueWire {
    #[default]
    TimedOut,
    TooLarge,
    UnsupportedFormat,
    AccessDenied,
    NotFound,
    ProviderError,
    RateLimited,
    InvalidResponse,
    ConnectionNotConfigured,
    CredentialsMissing,
    NotAFile,
    LfsPointer,
    DirectConversation,
}

/// The part of a data-processing approval a refusal names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DataApprovalPartWire {
    #[default]
    Provider,
    ModelId,
    Purpose,
    TrainingUseExcluded,
    AbuseLogRetentionAccepted,
    AbuseLogNote,
    SubprocessorsReviewedOn,
}

/// The channel of an uploaded original a refusal names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum OriginalKindWire {
    #[default]
    Pdf,
    Docx,
    Image,
}

/// The kind of generated artifact draft a refusal names.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DraftKindWire {
    #[default]
    Prd,
    Ux,
    Architecture,
    Epic,
    Story,
}

macro_rules! message_codes {
    ($($(#[$meta:meta])* $variant:ident $({ $($field:ident : $ty:ty),+ $(,)? })?;)+) => {
        /// A refusal's closed code with its typed arguments. Serialized with
        /// serde's default tagging: a unit code is its name, a code with
        /// arguments is `{"Name": {"argument": value}}`.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
        pub enum MessageCodeWire {
            $($(#[$meta])* $variant $({ $($field: $ty),+ })?,)+
        }

        impl MessageCodeWire {
            /// One value per code, arguments at fixed samples. Tests walk it:
            /// a new code is listed here by being declared.
            pub const SAMPLES: &'static [MessageCodeWire] = &[
                $(MessageCodeWire::$variant $({ $($field: <$ty as Sample>::SAMPLE),+ })?,)+
            ];
        }
    };
}

message_codes! {
    // ── Every request ─────────────────────────────────────────────────────
    /// A topic read was refused: nonexistent, inaccessible or unresolvable id,
    /// deliberately indistinguishable.
    TopicUnavailable;
    /// A target the member may not know: missing and out of scope are the
    /// same code.
    NotFound;
    Unauthenticated;
    Denied;
    /// A request that conflicts with the current state of the target.
    RequestConflict;
    /// The topic moved since the member loaded it; reload to compare.
    ContextChanged;
    /// The service could not be reached; the outcome is unknown.
    Unavailable;
    /// The server's read has not yet caught up with the member's write.
    ReflectionPending;
    InvalidRequest;
    PersonRequired;
    NotTopicMember;
    RelatedMembersOnly;
    // ── AI jobs ───────────────────────────────────────────────────────────
    BudgetExhausted;
    AiUnavailable;
    /// The server has no usable AI model setup, which only an administrator
    /// can change; said to a member of the topic only.
    AiNotConfigured;
    EvidenceChanged;
    NotRelated;
    NoWording;
    SourceNotSent;
    CallInterrupted;
    CallConflict;
    CallDenied;
    CallUnavailable;
    /// The private AI session could not be read or written; the request was
    /// refused, not left unknown.
    SessionUnavailable;
    // ── Input rules every form shares ─────────────────────────────────────
    Required { field: RefusalFieldWire };
    Choose { field: RefusalFieldWire };
    ControlCharacters { field: RefusalFieldWire };
    OneLine { field: RefusalFieldWire };
    TooLong { field: RefusalFieldWire, limit: u64 };
    MarkerLine { field: RefusalFieldWire };
    DateFormat { field: RefusalFieldWire };
    // ── Materials ─────────────────────────────────────────────────────────
    ChooseMarkdownFile;
    ChooseMaterialFile;
    ChooseUploadedOriginal;
    ChooseOriginalOf { kind: OriginalKindWire };
    UploadOriginalFirst { kind: OriginalKindWire };
    NotOriginalOf { kind: OriginalKindWire };
    OriginalTooLarge { kind: OriginalKindWire };
    UnsupportedOriginal;
    OriginalMissing;
    OriginalDigestMismatch;
    OriginalExpired;
    MarkdownEmpty;
    ImageOnlyInterpretation;
    InterpretationRequired;
    OfflineTakesNoFile;
    OnlyMissingTakesReason;
    ExplanationHasNoQuote;
    MissingHasNoQuote;
    RevisionNotRegistrant;
    StopSharingFirst;
    MaterialWithdrawn;
    WithdrawNotRegistrant;
    AccessLossAlreadyReported;
    DeletionAlreadyRequested;
    OnlineChangesThroughSource;
    ChannelChanged;
    MissingRecordNoRevision;
    EvidenceWithdrawn;
    EvidenceNotFetched;
    EvidenceScopeRevoked;
    EvidenceUnconfirmed;
    // ── Topic profile ─────────────────────────────────────────────────────
    OwnerNotMember;
    OwnerChangeNotAllowed;
    InvariantExists;
    KeyQuestionExists;
    // ── Claims and objections ─────────────────────────────────────────────
    ReadableEvidenceRequired;
    ObjectionAcceptNeedsEvidence;
    ObjectionEvidenceNotVisible;
    ObjectionEvidenceNotCited;
    ObjectionAlreadyResolved;
    ObjectionPositionMaintained;
    IfPremiseNotVerifiable;
    ClaimSelfRelation;
    ClaimRelationExists;
    // ── Understanding, agreement, officialization ─────────────────────────
    NoKeyQuestions;
    NoDecisionWording;
    DecisionWordingExists;
    AlignRequired { topic_version: u64 };
    OfficializeNeedsAgreement;
    AlreadyOfficial;
    OfficializeOnlyRelated;
    NoWordingToOfficialize;
    PremiseNotInTopic;
    TooManyPremises;
    DuplicatePremise;
    ReconsiderationNotRelated;
    NoOpenReconsideration;
    ReconsiderationConfirmed;
    // ── Executions ────────────────────────────────────────────────────────
    ExecutionNeedsOfficial;
    ExecutionNotRelated;
    ExecutionNotRecorder;
    ExecutionNotJudge;
    ExecutionCompleted;
    ExecutionStopped;
    ExecutionHalted;
    ExecutionJudgmentHalted;
    ExecutionJudgmentStopped;
    ExecutionJudgmentResume;
    // ── Participation scope objections ────────────────────────────────────
    ScopeNotMember;
    ScopeAlreadyRelated;
    ScopeObjectionOpen;
    ScopeNotParty;
    ScopeObjectionDecided;
    ScopeObjectionSuperseded;
    // ── Concepts ──────────────────────────────────────────────────────────
    TooManySources;
    DuplicateSource;
    MeaningSelfRelation;
    RelationExists;
    LinkExists;
    RecordRetracted;
    ConceptNotInTopic;
    RelationNotInTopic;
    ConceptCannotBeRecorded;
    SourceUnavailable;
    TargetUnavailable;
    // ── Artifacts ─────────────────────────────────────────────────────────
    UnknownDraftKind;
    DraftNeedsOfficial { kind: DraftKindWire };
    DraftCannotBeComposed { kind: DraftKindWire };
    NoDraftYet { kind: DraftKindWire };
    DraftBoundariesLost { kind: DraftKindWire };
    DraftLineageLimit { kind: DraftKindWire };
    DraftUpToDate { kind: DraftKindWire };
    DraftSourceUnavailable;
    AffectedPartUndetermined;
    AffectedPartUnmarkable;
    ReviewNeededBeforeMark;
    ArtifactNotRelated;
    ArtifactVersionMissing;
    ArtifactAlreadyMarked;
    // ── Handoff and delivery ──────────────────────────────────────────────
    TooManyHandoffItems;
    DuplicateHandoffItem;
    HandoffSelectionChanged;
    HandoffTooLarge;
    HandoffPreviewAgain;
    HandoffConfirmItems;
    HandoffNotAllIncluded;
    HandoffBundleChanged;
    HandoffExportChanged;
    DeliveryInFuture;
    DeliveryBeforeExport;
    ConfirmDelivery;
    AlreadyDelivered;
    RedeliveryNotDelivered { export: u64 };
    RedeliveredAs { export: u64, by: u64 };
    RedeliveryTargetDiffers { export: u64 };
    RedeliveryBranch { export: u64 };
    // ── Client relay ──────────────────────────────────────────────────────
    NoSuchClientQuestion;
    ClientSaidInFuture;
    ClientRelayedInFuture;
    ClientCheckedInFuture;
    ClientCheckedBeforeRelay;
    ResultRelayedInFuture;
    ResultRelayedBeforeOfficial;
    ClientReviewBeforeRelay;
    TooManyClientChanges;
    DuplicateClientChange;
    UnknownClientChange;
    TooManyClientStatements;
    DuplicateClientStatement;
    UnknownClientStatement;
    NoSuchClientStatement;
    NotStatementRecorder;
    StatementSuperseded;
    QuestionAnswered;
    QuestionNotRelayed;
    NoSuchRelay;
    NoResponseRecorded;
    RelayNeedsOfficial;
    NoSuchResultRelay;
    NoSuchClientResponse;
    NotResponseRecorder;
    ClientMarksNotAllowed;
    UnknownClientEvidence;
    ConditionsOnlyWithAcceptance;
    PreviewFirst;
    // ── Online, Git and conversation materials ────────────────────────────
    OnlineAddressNotAbsolute;
    OnlineAddressUserinfo;
    OnlineAddressQuery;
    OnlineAddressNotAllowed;
    OnlinePreviewFirst;
    OnlineChanged;
    OnlineNowFetchable;
    OnlineMaterialUnavailable;
    OnlineNotRegistrant;
    OnlineNotUnconfirmed;
    OnlineScopeRevoked;
    OnlineRefetchFailed { issue: ConnectorIssueWire };
    OnlineNoSource;
    OnlineRefreshUnconfirmed;
    OnlineAdoptUnavailable;
    OnlineNoNewer;
    OnlineAdoptStale;
    GitRefNameInvalid;
    GitRefCommitInvalid;
    GitPreviewFirst;
    GitNotAllowed;
    GitFixedRef;
    ConversationLinkInvalid;
    ConversationLinkOtherChannel;
    ConversationLinkIsReply;
    ConversationWindowFormat;
    ConversationWindowOrder;
    ConversationWindowFuture;
    ConversationWindowTooLong { days: u64 };
    ConversationPreviewFirst;
    ConversationNotAllowed;
    ConversationChanged;
    ConversationNowFetchable;
    ConversationDirectRefused;
    ConversationRefetchFailed { issue: ConnectorIssueWire };
    ImportInProgress;
    ImportRateLimited;
    ImportsBusy;
    // ── Sharing and settings ──────────────────────────────────────────────
    DuplicateShareItem;
    SharingRecipientCannot;
    SharingChanged;
    SharingUnavailable;
    NotSharer;
    InvalidRecipients;
    DataApprovalConflict;
    NoApprovalToWithdraw;
    DataApprovalEmpty { part: DataApprovalPartWire };
    DataApprovalCriterion { part: DataApprovalPartWire };
    AccountMismatch;
    // ── Key questions, breadth and depth, drafts, experts ─────────────────
    TooManyKeyQuestions;
    KeyQuestionBlank;
    KeyQuestionMultiline;
    KeyQuestionTooLong { limit: u64 };
    InvalidProposalSelection;
    ProposalsOutOfDate;
    ProposalsGone;
    TooManyAreas { limit: u64 };
    AreaBlank;
    AreaMultiline;
    AreaTooLong { limit: u64 };
    DuplicateArea;
    TooManyDraftMaterials;
    DuplicateDraftMaterial;
    DraftUsedPrivateMaterial;
    RecipientIneligible;
    RequestAlreadySent;
    AnswerFromDeletedOriginal;
    NoOtherRelatedMember;
    SuggestionTooLong;
    ExchangeNotOpen;
    NoAnswerToWithdraw;
}

impl MessageCodeWire {
    /// The input this refusal is about, when it is tied to one field of a form.
    pub fn field(&self) -> Option<RefusalFieldWire> {
        use RefusalFieldWire as F;
        match *self {
            Self::Required { field }
            | Self::Choose { field }
            | Self::ControlCharacters { field }
            | Self::OneLine { field }
            | Self::TooLong { field, .. }
            | Self::MarkerLine { field }
            | Self::DateFormat { field } => Some(field),
            Self::ChooseMarkdownFile | Self::MarkdownEmpty => Some(F::MarkdownFile),
            Self::ChooseMaterialFile
            | Self::ChooseUploadedOriginal
            | Self::ChooseOriginalOf { .. }
            | Self::UploadOriginalFirst { .. }
            | Self::NotOriginalOf { .. }
            | Self::OriginalTooLarge { .. }
            | Self::UnsupportedOriginal
            | Self::ImageOnlyInterpretation
            | Self::OriginalMissing
            | Self::OriginalDigestMismatch
            | Self::OriginalExpired => Some(F::MaterialFile),
            Self::InterpretationRequired => Some(F::Interpretation),
            Self::OfflineTakesNoFile => Some(F::MaterialInput),
            Self::OnlyMissingTakesReason
            | Self::ExplanationHasNoQuote
            | Self::MissingHasNoQuote => Some(F::OfflineKind),
            Self::ReadableEvidenceRequired
            | Self::ObjectionAcceptNeedsEvidence
            | Self::ObjectionEvidenceNotVisible
            | Self::EvidenceWithdrawn
            | Self::EvidenceNotFetched
            | Self::EvidenceScopeRevoked
            | Self::EvidenceUnconfirmed => Some(F::ReadableEvidence),
            Self::ObjectionEvidenceNotCited => Some(F::TargetCitedEvidence),
            Self::IfPremiseNotVerifiable => Some(F::VerificationState),
            Self::ClaimSelfRelation | Self::ClaimRelationExists => Some(F::ToClaim),
            Self::TooManyClientStatements
            | Self::DuplicateClientStatement
            | Self::UnknownClientStatement => Some(F::ClientStatements),
            Self::TooManyPremises | Self::DuplicatePremise | Self::PremiseNotInTopic => {
                Some(F::Premises)
            }
            Self::MeaningSelfRelation => Some(F::ConceptTo),
            Self::TooManySources | Self::DuplicateSource => Some(F::Sources),
            Self::ExecutionJudgmentHalted
            | Self::ExecutionJudgmentStopped
            | Self::ExecutionJudgmentResume => Some(F::ExecutionJudgment),
            Self::UnknownDraftKind => Some(F::DraftKind),
            Self::ClientSaidInFuture | Self::ClientReviewBeforeRelay => Some(F::ClientSaidOn),
            Self::ClientRelayedInFuture
            | Self::ResultRelayedInFuture
            | Self::ResultRelayedBeforeOfficial => Some(F::ClientRelayedOn),
            Self::ClientCheckedInFuture | Self::ClientCheckedBeforeRelay => {
                Some(F::ClientCheckedOn)
            }
            Self::TooManyClientChanges
            | Self::DuplicateClientChange
            | Self::UnknownClientChange
            | Self::ClientMarksNotAllowed => Some(F::ClientChanges),
            Self::ConditionsOnlyWithAcceptance => Some(F::ClientConditions),
            Self::UnknownClientEvidence => Some(F::ClientEvidence),
            Self::DeliveryInFuture | Self::DeliveryBeforeExport => Some(F::DeliveryDate),
            Self::ConfirmDelivery => Some(F::DeliveryConfirmation),
            Self::TooManyHandoffItems | Self::DuplicateHandoffItem => Some(F::HandoffItems),
            Self::OnlineAddressNotAbsolute
            | Self::OnlineAddressUserinfo
            | Self::OnlineAddressQuery
            | Self::OnlineAddressNotAllowed => Some(F::OnlineAddress),
            Self::GitRefNameInvalid | Self::GitRefCommitInvalid => Some(F::GitRef),
            Self::ConversationLinkInvalid
            | Self::ConversationLinkOtherChannel
            | Self::ConversationLinkIsReply => Some(F::ConversationLink),
            Self::ConversationWindowFormat
            | Self::ConversationWindowOrder
            | Self::ConversationWindowFuture
            | Self::ConversationWindowTooLong { .. } => Some(F::ConversationWindow),
            Self::DuplicateShareItem => Some(F::ShareItems),
            Self::TooManyKeyQuestions
            | Self::KeyQuestionBlank
            | Self::KeyQuestionMultiline
            | Self::KeyQuestionTooLong { .. } => Some(F::KeyQuestion),
            Self::InvalidProposalSelection => Some(F::ProposalSelection),
            Self::TooManyAreas { .. }
            | Self::AreaBlank
            | Self::AreaMultiline
            | Self::AreaTooLong { .. }
            | Self::DuplicateArea => Some(F::Areas),
            Self::TooManyDraftMaterials | Self::DuplicateDraftMaterial => Some(F::DraftMaterials),
            _ => None,
        }
    }
}

/// Refusal detail placed in the error payload `data`, and the body of the
/// one HTTP error envelope.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct RefusalWire {
    pub schema_version: u32,
    pub code: MessageCodeWire,
}

/// Error-payload `data` for a refusal with `code`.
pub fn refusal_details(code: MessageCodeWire) -> serde_json::Value {
    serde_json::to_value(RefusalWire {
        schema_version: WIRE_SCHEMA_VERSION,
        code,
    })
    .unwrap_or(serde_json::Value::Null)
}

/// The name of `code`, the token a refusal's payload `message` carries (the
/// message is never shown and never read).
pub fn refusal_token(code: MessageCodeWire) -> String {
    match serde_json::to_value(code) {
        Ok(serde_json::Value::String(name)) => name,
        Ok(serde_json::Value::Object(arguments)) => {
            arguments.keys().next().cloned().unwrap_or_default()
        }
        _ => String::new(),
    }
}

/// Decode refusal details; a different schema version or an unknown/undecodable
/// shape yields `None`.
pub fn refusal_code(details: &serde_json::Value) -> Option<MessageCodeWire> {
    let refusal = RefusalWire::deserialize(details).ok()?;
    (refusal.schema_version == WIRE_SCHEMA_VERSION).then_some(refusal.code)
}

/// The one HTTP error envelope: a status, this body. It carries the same
/// versioned code and arguments as a server-function refusal, never a sentence.
pub type ErrorEnvelopeWire = RefusalWire;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_have_the_exact_wire_shape() {
        let refusal = RefusalWire {
            schema_version: WIRE_SCHEMA_VERSION,
            code: MessageCodeWire::TopicUnavailable,
        };
        assert_eq!(
            serde_json::to_string(&refusal).expect("json"),
            r#"{"schema_version":1,"code":"TopicUnavailable"}"#
        );
        let expected: serde_json::Value =
            serde_json::from_str(r#"{"schema_version":1,"code":"TopicUnavailable"}"#)
                .expect("json");
        assert_eq!(refusal_details(MessageCodeWire::TopicUnavailable), expected);
    }

    #[test]
    fn a_redelivery_refusal_carries_only_the_code_and_export_numbers() {
        let details = refusal_details(MessageCodeWire::RedeliveredAs { export: 1, by: 2 });
        assert_eq!(
            details,
            serde_json::json!({
                "schema_version": 1,
                "code": {"RedeliveredAs": {"export": 1, "by": 2}}
            })
        );
        assert_eq!(
            refusal_code(&details),
            Some(MessageCodeWire::RedeliveredAs { export: 1, by: 2 })
        );
    }

    #[test]
    fn every_code_round_trips_and_names_itself() {
        let mut tokens = std::collections::BTreeSet::new();
        for code in MessageCodeWire::SAMPLES {
            let details = refusal_details(*code);
            assert_eq!(refusal_code(&details), Some(*code), "{code:?}");
            let token = refusal_token(*code);
            assert!(!token.is_empty(), "{code:?}");
            assert!(tokens.insert(token.clone()), "{token} is declared twice");
        }
        assert_eq!(tokens.len(), MessageCodeWire::SAMPLES.len());
    }

    #[test]
    fn unknown_code_other_version_or_shape_decode_to_none() {
        for raw in [
            r#"{"schema_version":1,"code":"SomethingNew"}"#,
            r#"{"schema_version":1,"code":{"SomethingNew":{"export":1}}}"#,
            r#"{"schema_version":1,"code":{"RedeliveredAs":{"export":"one"}}}"#,
            r#"{"schema_version":2,"code":"TopicUnavailable"}"#,
            r#"{"schema_version":0,"code":"TopicUnavailable"}"#,
            r#"{"code":"TopicUnavailable"}"#,
            r#""TopicUnavailable""#,
            "null",
            "[]",
        ] {
            let details: serde_json::Value = serde_json::from_str(raw).expect("json");
            assert_eq!(refusal_code(&details), None, "{raw}");
        }
    }

    #[test]
    fn the_http_envelope_is_the_same_body_as_the_payload_data() {
        let envelope = ErrorEnvelopeWire {
            schema_version: WIRE_SCHEMA_VERSION,
            code: MessageCodeWire::NotFound,
        };
        assert_eq!(
            serde_json::to_value(envelope).expect("json"),
            refusal_details(MessageCodeWire::NotFound)
        );
    }
}
