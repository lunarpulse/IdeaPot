//! The closed code of every domain refusal that can reach a member. A domain
//! error's own sentence stays inside the domain; the screen words the code.
//! A refusal that is not the member's to fix (a malformed reference, a stream
//! out of order) is the general `InvalidRequest`.

use ideapot_domain::{
    agreement::{reconsideration::ReconsiderationError, AgreementError},
    ai_session::AiSessionError,
    alignment::AlignmentError,
    automatic_questions::AutomaticRunError,
    claim::{ClaimError, ObjectionError},
    client_relay::ClientRelayError,
    concept::ConceptError,
    data_processing::DataProcessingError,
    delivery::{DeliveryError, SelectionError},
    execution::ExecutionError,
    expert_exchange::ExpertExchangeError,
    sharing::SharingError,
    source::SourceError,
    stance::StanceError,
    topic::{scope_objection::ScopeObjectionError, MembershipDecisionError, TopicWorkbenchError},
    DomainError,
};
use ideapot_wire::{MessageCodeWire as C, RefusalFieldWire as F};

/// A refusal that is one closed code.
pub trait Refuse {
    fn code(&self) -> C;
}

impl Refuse for C {
    fn code(&self) -> C {
        *self
    }
}

impl Refuse for AgreementError {
    fn code(&self) -> C {
        match *self {
            Self::NotRelated => C::RelatedMembersOnly,
            Self::NoDecision => C::NoDecisionWording,
            Self::DecisionAlreadyExists => C::DecisionWordingExists,
            Self::AlreadyRecorded => C::RequestConflict,
            Self::InvalidContentReference => C::InvalidRequest,
            Self::InvalidDecisionId => C::NotFound,
            Self::Conflict => C::ContextChanged,
            Self::AlignRequired { topic_version } => C::AlignRequired { topic_version },
            Self::NotConsensus => C::OfficializeNeedsAgreement,
            Self::AlreadyOfficial => C::AlreadyOfficial,
            Self::InvalidPremise => C::PremiseNotInTopic,
            Self::TooManyPremises => C::TooManyPremises,
            Self::DuplicatePremise => C::DuplicatePremise,
        }
    }
}

impl Refuse for ReconsiderationError {
    fn code(&self) -> C {
        match self {
            Self::NotRelated => C::ReconsiderationNotRelated,
            Self::NotOpen => C::NoOpenReconsideration,
            Self::AlreadyConfirmed => C::ReconsiderationConfirmed,
            Self::InvalidContentReference | Self::OutOfOrder => C::InvalidRequest,
            Self::Conflict => C::ContextChanged,
        }
    }
}

impl Refuse for AiSessionError {
    fn code(&self) -> C {
        match self {
            Self::OwnerMismatch | Self::SessionMissing => C::NotFound,
            Self::BudgetExhausted => C::BudgetExhausted,
            Self::RecipientIneligible => C::RecipientIneligible,
            Self::RequestAlreadyDispatched => C::RequestAlreadySent,
            Self::InvalidLimit
            | Self::InvalidIncrease
            | Self::InvalidKeyQuestions
            | Self::AdmissionMismatch => C::InvalidRequest,
        }
    }
}

impl Refuse for AlignmentError {
    fn code(&self) -> C {
        match self {
            Self::NoKeyQuestions => C::NoKeyQuestions,
            Self::AlreadyRecorded | Self::AlreadyInvalidated => C::RequestConflict,
            Self::NotRecorded => C::NotFound,
            Self::TargetMismatch | Self::PersonalSetMismatch => C::ContextChanged,
            Self::UnknownQuestion
            | Self::DuplicateAnswer
            | Self::InvalidContentReference
            | Self::InvalidVersion
            | Self::InvalidMarks => C::InvalidRequest,
        }
    }
}

impl Refuse for AutomaticRunError {
    fn code(&self) -> C {
        match self {
            Self::RunMissing
            | Self::OwnerMismatch
            | Self::SessionMismatch
            | Self::QuestionMissing => C::NotFound,
            Self::VersionMismatch => C::ContextChanged,
            Self::RunAlreadyStarted
            | Self::RunNotActive
            | Self::QuestionPending
            | Self::QuestionAlreadyAnswered
            | Self::DuplicateQuestion
            | Self::StepAlreadyRecorded
            | Self::CheckTargetAlreadyRecorded
            | Self::CheckTargetRecorded => C::RequestConflict,
            Self::StepInvalid
            | Self::CheckTargetInvalid
            | Self::ContinuationInvalid
            | Self::CoverInvalid => C::InvalidRequest,
        }
    }
}

impl Refuse for ClaimError {
    fn code(&self) -> C {
        match self {
            Self::AlreadyRecorded => C::RequestConflict,
            Self::NotFound | Self::TopicMismatch => C::NotFound,
            Self::EvidenceRequired => C::ReadableEvidenceRequired,
            Self::ReviewResultRequired => C::Required {
                field: F::ReviewResult,
            },
            Self::ConditionRequired => C::Required {
                field: F::ConfirmationCondition,
            },
            Self::IfPremiseCannotBeVerified => C::IfPremiseNotVerifiable,
            Self::SelfRelation => C::ClaimSelfRelation,
            Self::DuplicateRelation => C::ClaimRelationExists,
            Self::InvalidContentReference => C::InvalidRequest,
        }
    }
}

impl Refuse for ObjectionError {
    fn code(&self) -> C {
        match self {
            Self::NotFound | Self::TopicMismatch => C::NotFound,
            Self::InvalidReference | Self::InvalidResolution => C::InvalidRequest,
            Self::CitationNotOnClaim => C::ObjectionEvidenceNotCited,
            Self::DuplicatePosition => C::ObjectionPositionMaintained,
            Self::AlreadyResolved => C::ObjectionAlreadyResolved,
        }
    }
}

impl Refuse for ClientRelayError {
    fn code(&self) -> C {
        match self {
            Self::NotMember => C::NotTopicMember,
            Self::NoSuchQuestion => C::NoSuchClientQuestion,
            Self::SaidAfterRecording => C::ClientSaidInFuture,
            Self::InvalidContentReference | Self::OutOfOrder => C::InvalidRequest,
            Self::Conflict => C::ContextChanged,
            Self::TooManyContextTargets => C::TooManyClientChanges,
            Self::DuplicateContextTarget => C::DuplicateClientChange,
            Self::NoSuchContextTarget => C::UnknownClientChange,
            Self::TooManyCitedStatements => C::TooManyClientStatements,
            Self::DuplicateCitedStatement => C::DuplicateClientStatement,
            Self::NoSuchClientStatement => C::UnknownClientStatement,
            Self::NoSuchStatement => C::NoSuchClientStatement,
            Self::NotRecorder => C::NotStatementRecorder,
            Self::AlreadySuperseded => C::StatementSuperseded,
            Self::RelayedAfterRecording => C::ClientRelayedInFuture,
            Self::CheckedAfterRecording => C::ClientCheckedInFuture,
            Self::AlreadyAnswered => C::QuestionAnswered,
            Self::NotRelayed => C::QuestionNotRelayed,
            Self::NoSuchRelay => C::NoSuchRelay,
            Self::NoResponseAlreadyRecorded => C::NoResponseRecorded,
            Self::CheckedBeforeRelay => C::ClientCheckedBeforeRelay,
            Self::NoOfficialContent => C::RelayNeedsOfficial,
            Self::ResultRelayedAfterRecording => C::ResultRelayedInFuture,
            Self::RelayedBeforeOfficialization => C::ResultRelayedBeforeOfficial,
            Self::NoSuchResultRelay => C::NoSuchResultRelay,
            Self::NoSuchReview => C::NoSuchClientResponse,
            Self::NotTheReviewRecorder => C::NotResponseRecorder,
            Self::ReviewSaidBeforeRelay => C::ClientReviewBeforeRelay,
            Self::ContextMarksNotAllowed => C::ClientMarksNotAllowed,
            Self::NoSuchEvidence => C::UnknownClientEvidence,
        }
    }
}

impl Refuse for ConceptError {
    fn code(&self) -> C {
        match self {
            Self::NotMember => C::NotTopicMember,
            Self::OutOfOrder | Self::InvalidReference | Self::InvalidSources => {
                C::ConceptCannotBeRecorded
            }
            Self::NoSuchConcept | Self::NoSuchMeaning => C::ConceptNotInTopic,
            Self::StaleVersion => C::ContextChanged,
            Self::SelfRelation => C::MeaningSelfRelation,
            Self::DuplicateRelation => C::RelationExists,
            Self::DuplicateLink => C::LinkExists,
            Self::NoSuchRelation | Self::NoSuchLink => C::RelationNotInTopic,
            Self::Retracted => C::RecordRetracted,
        }
    }
}

impl Refuse for DataProcessingError {
    fn code(&self) -> C {
        C::InvalidRequest
    }
}

impl Refuse for DeliveryError {
    fn code(&self) -> C {
        match self {
            Self::NotMember => C::NotTopicMember,
            Self::UnknownExport => C::NotFound,
            Self::AlreadyDelivered => C::AlreadyDelivered,
            Self::DeliveredInFuture => C::DeliveryInFuture,
            Self::DeliveredBeforeExport => C::DeliveryBeforeExport,
            Self::InvalidDate => C::Required {
                field: F::DeliveryDate,
            },
            Self::InvalidDigest
            | Self::InvalidItems
            | Self::TooManyInputs
            | Self::InvalidReference
            | Self::InvalidSchema
            | Self::OutOfOrder
            | Self::Overflow
            | Self::MissingField
            | Self::InvalidLink
            | Self::Redelivery(_) => C::InvalidRequest,
        }
    }
}

impl Refuse for SelectionError {
    fn code(&self) -> C {
        match self {
            Self::Empty => C::Choose {
                field: F::HandoffItems,
            },
            Self::TooMany => C::TooManyHandoffItems,
            Self::Duplicate => C::DuplicateHandoffItem,
        }
    }
}

impl Refuse for ExecutionError {
    fn code(&self) -> C {
        match self {
            Self::NotRelated => C::ExecutionNotRelated,
            Self::NoOfficialContent => C::ExecutionNeedsOfficial,
            Self::InvalidAssignee => C::Choose {
                field: F::ExecutionAssignee,
            },
            Self::NoSuchExecution => C::NotFound,
            Self::NotRecorder => C::ExecutionNotRecorder,
            Self::NotJudge => C::ExecutionNotJudge,
            Self::Completed => C::ExecutionCompleted,
            Self::Stopped => C::ExecutionStopped,
            Self::Halted => C::ExecutionHalted,
            Self::ResumeNotStopped => C::ExecutionJudgmentResume,
            Self::StoppedNeedsResume => C::ExecutionJudgmentStopped,
            Self::HaltedNeedsJudgment => C::ExecutionJudgmentHalted,
            Self::ConditionsRequired => C::Required {
                field: F::ExecutionConditions,
            },
            Self::InvalidContentReference | Self::OutOfOrder => C::InvalidRequest,
            Self::Conflict => C::ContextChanged,
        }
    }
}

impl Refuse for ExpertExchangeError {
    fn code(&self) -> C {
        match self {
            Self::NotVisible => C::NotFound,
            Self::NotOpen => C::ExchangeNotOpen,
            Self::NotAnswered => C::NoAnswerToWithdraw,
        }
    }
}

impl Refuse for SharingError {
    fn code(&self) -> C {
        match self {
            Self::AlreadyShared | Self::AlreadyStopped => C::RequestConflict,
            Self::NotShared => C::NotFound,
            Self::NotSharer => C::NotSharer,
            Self::InvalidRecipients => C::InvalidRecipients,
            Self::InvalidContentReference => C::InvalidRequest,
        }
    }
}

impl Refuse for SourceError {
    fn code(&self) -> C {
        match self {
            Self::AlreadyRegistered => C::RequestConflict,
            Self::ConnectorRevision => C::OnlineChangesThroughSource,
            Self::InvalidConnectorSource
            | Self::InvalidAttachment
            | Self::InvalidContentReference => C::InvalidRequest,
            Self::ChannelChanged => C::ChannelChanged,
            Self::InvalidOfflineRecord => C::OfflineTakesNoFile,
            Self::NotRegistered => C::NotFound,
            Self::MissingRecordRevision => C::MissingRecordNoRevision,
            Self::RevisionDenied => C::RevisionNotRegistrant,
            Self::VersionMismatch => C::ContextChanged,
            Self::Withdrawn => C::MaterialWithdrawn,
            Self::WithdrawalDenied => C::WithdrawNotRegistrant,
            Self::AccessLossAlreadyRecorded => C::AccessLossAlreadyReported,
            Self::DeletionAlreadyRequested => C::DeletionAlreadyRequested,
        }
    }
}

impl Refuse for StanceError {
    fn code(&self) -> C {
        match self {
            Self::AlreadyRecorded => C::RequestConflict,
            Self::InvalidContentReference => C::InvalidRequest,
        }
    }
}

impl Refuse for MembershipDecisionError {
    fn code(&self) -> C {
        match self {
            Self::TopicMismatch => C::NotFound,
            Self::AlreadyMember | Self::AlreadyRelated => C::RequestConflict,
            Self::NotMember => C::NotTopicMember,
            Self::RelatedNonMember => C::InvalidRequest,
        }
    }
}

impl Refuse for TopicWorkbenchError {
    fn code(&self) -> C {
        match self {
            Self::TopicMismatch | Self::InvariantMissing => C::NotFound,
            Self::PurposeVersion | Self::ProfileVersion => C::ContextChanged,
            Self::InvariantExists => C::InvariantExists,
            Self::KeyQuestionExists => C::KeyQuestionExists,
            Self::InvalidContentReference => C::InvalidRequest,
            Self::OwnerChangeNotByOwner => C::OwnerChangeNotAllowed,
            Self::OwnerNotMember => C::OwnerNotMember,
        }
    }
}

impl Refuse for ScopeObjectionError {
    fn code(&self) -> C {
        match self {
            Self::NotMember => C::ScopeNotMember,
            Self::AlreadyRelated => C::ScopeAlreadyRelated,
            Self::AlreadyOpen => C::ScopeObjectionOpen,
            Self::NoSuchObjection => C::NotFound,
            Self::NotParty => C::ScopeNotParty,
            Self::Resolved => C::ScopeObjectionDecided,
            Self::Superseded => C::ScopeObjectionSuperseded,
            Self::InvalidContentReference | Self::OutOfOrder => C::InvalidRequest,
            Self::Conflict => C::ContextChanged,
        }
    }
}

impl Refuse for DomainError {
    fn code(&self) -> C {
        C::InvalidRequest
    }
}
