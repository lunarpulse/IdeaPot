// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! IdeaPot application — use-case services, ports (traits), process, projections.
//!
//! Dependencies: `domain`, `kernel`, `wire`.

pub mod attachment_lifecycle;
pub mod checkpoint;
pub mod connectors_config;
pub mod input_budget;
pub mod ports;
pub mod projections;
pub mod recovery_commit;
pub mod recovery_erasure;
pub mod recovery_replay;
pub mod recovery_resolve;
pub use ideapot_domain::recovery;
pub mod services;
pub mod testkit;

// Re-export domain types that adapters need (adapters depend on application, not domain).
// Guard A: adapters NEVER import directly from ideapot-domain.
pub use ideapot_domain::{
    access::{
        decide_access, evolve_topic_access, notification_decision, notification_topic,
        AccessDecision, AccessTarget, SessionNotificationFacts, TopicAccessFacts,
    },
    agreement::{
        self, official_stream_id,
        premise::{PremiseGraph, PremiseHit},
        reconsideration::{
            AgreedOfficial, Closure, ConfirmNoChange, NoChangeConfirmation, NoChangeConfirmed,
            NoChangeTally, OpenReconsideration, ReconsiderationClosed, ReconsiderationError,
            ReconsiderationEvent, ReconsiderationOpened, ReconsiderationRecord,
            ReconsiderationState,
        },
        AgreementError, ConsensusBlockReason, ConsensusOutcome, ConsensusTally,
        DecisionOfficialized, DecisionPosition, DecisionProposed, DecisionRevised, DecisionState,
        DecisionStatementRecorded, DecisionVersion, OfficialAgreement, OfficialState,
        ProposeDecision, RecordDecisionStatement, ReviseDecision, StatementAudience,
        StatementState,
    },
    ai_session::{
        AdoptKeyQuestions, AdoptedKeyQuestion, AiSessionError, AiSessionEvent, AiSessionState,
        AskQuestion, BudgetBlock, ComposeSummary, DispatchExpertRequest, ExpertRequestFacts,
        ExpertRequestScope, ExpertRequestStatus, OpenAiSession, RaiseQuestionLimit, RecordInsight,
        RequestExpert, ResumeAiSession,
    },
    alignment::{
        AlignmentError, AlignmentInvalidated, AlignmentOutcome, AlignmentRecorded, AlignmentState,
        InvalidateAlignment, KeyQuestionAnswer, MarkedMisunderstanding, MisunderstandingMark,
        PersonalAnswer, PersonalAnswers, PersonalKeyQuestionAnswer, PersonalKeyQuestionFacts,
        PersonalKeyQuestionSet, PersonalKeyQuestions, RecordAlignment,
    },
    artifact::{
        compute_span_anchors, decide_import, decide_link_to_topic, decide_record_impact,
        decide_reimport, evolve as artifact_evolve, initial_state as initial_artifact_state,
        ArtifactImpactRecorded, ArtifactImported, ArtifactLinkedToTopic, ArtifactState,
        ArtifactVersionCreated, BlockType, ImportArtifact, LinkArtifactToTopic,
        RecordArtifactImpact, ReimportArtifact, SourceKind, SourceRef, SpanAnchor,
    },
    canonicalize,
    comment::{evolve as comment_evolve, initial_state as initial_comment_state},
    constitution_version,
    data_processing::{
        ApprovalBook, ApprovalCriteria, ApprovalKeyState, ApproveDataProcessing,
        DataProcessingApprovalRevoked, DataProcessingApprovalSet, DataProcessingApproved,
        DataProcessingError, RevokeDataProcessingApproval, SetDataProcessingApproval,
    },
    execution::{
        self, execution_stream_id, ExecutionCompleted, ExecutionError, ExecutionEvent,
        ExecutionJudgment, ExecutionJudgmentHeld, ExecutionJudgmentRequested,
        ExecutionJudgmentStated, ExecutionProgressRecorded, ExecutionRecord, ExecutionRegistered,
        ExecutionState, ExecutionsState, HeldStatement, JudgmentRequestEffect, PendingReason,
        RequestJudgments, RequiredJudges, Reversibility, RoundStatus,
    },
    expert_exchange::{ExpertExchangeError, ExpertExchangeEvent, ExpertExchangeStatus},
    extract_policy_slice,
    notification::{
        self, decide_mark_read, decide_set_delivery, effective_delivery, importance,
        notification_preferences_stream_id, AttentionCategory, AttentionItemKey, Importance,
        NotificationDelivery, NotificationEvent, NotificationOrderViolation,
        NotificationPreferences,
    },
    open_round,
    sharing::{
        DerivativeInput, ItemShared, ShareItems, ShareState, ShareStopped, SharedItem,
        SharingError as SharingDomainError, StopSharing,
    },
    sharing_policy::{
        self, SharingAdminDesignated, SharingAdminRevoked, SharingAudience, SharingDefaultSet,
        SharingScope,
    },
    stance::{
        RecordStance, StanceAudience, StanceError, StancePosition, StanceRecorded, StanceState,
    },
    substrate::AddComment,
    topic::{
        decide as decide_open_topic, ContentRef, OpenTopic, PoseKeyQuestion, TopicKeyQuestionPosed,
        TopicMemberAdmitted, TopicMemberRelated, TopicMemberRemoved, TopicOpened,
    },
    AnchorComment, AnchorReceiptRecorded, ApprovalPolicy, BreakKind, CommentAdded, CommentAnchored,
    CommentState, CommentVisibility, Constitution, ConstitutionAmended, ConstitutionGenesis,
    ConstitutionState, DescentCheck, DescentVerificationInput, DomainError, DomainEvent,
    FrozenPolicyInputs, GroundingFormula, LazyConsensusPolicy, PolicyContext, PolicyOutcome,
    PolicySlice, RecordedDomainEvent, RoundOpened, Span, TextPositionSelector, TextQuoteSelector,
    VerifiedGenesis, VoteBudgetPolicy, WeightFormula,
};

// Re-export the wire-boundary provenance type — the comment handler is the
// first caller to populate it (Story 1.9).
pub use ideapot_wire::ProvenanceCausation;

/// Wraps a `RecordedDomainEvent` with optional forward-reserved provenance
/// causation metadata for ledger writes (Story 1.9).
///
/// Introduced because `RecordedDomainEvent` (domain) cannot carry
/// `ProvenanceCausation` (wire) without violating the dependency rule
/// (`domain → kernel` only — architecture.md AR-4). `LedgerWriterPort::append()`
/// accepts `Vec<EventWithMeta>`; existing callers wrap with `provenance: None`
/// (backward-compatible). The comment handler is the first caller to pass
/// `Some(ProvenanceCausation { .. })` — the first real population of the
/// wire envelope's forward-reserved provenance field (from Story 1.5a).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EventWithMeta {
    pub recorded: RecordedDomainEvent,
    pub provenance: Option<ProvenanceCausation>,
}

impl From<RecordedDomainEvent> for EventWithMeta {
    fn from(recorded: RecordedDomainEvent) -> Self {
        Self {
            recorded,
            provenance: None,
        }
    }
}

// Re-export kernel types adapters need.
pub use ideapot_kernel::hashchain::{Actor, ActorKind, EventHeader, EventId};
pub use ideapot_kernel::{EpistemicTier, LedgerPosition, Uuid};
pub use services::impact::{ImpactChange, ImpactCurrent, ImpactReview, ImpactReviewService};

// Re-export determinism port traits (adapters and composition root depend on application).
pub use ideapot_domain::ai_session::{
    AUTOMATIC_ANSWER_REVIEW_PURPOSE, AUTOMATIC_CONTEXT_CHECK_PURPOSE, AUTOMATIC_QUESTION_PURPOSE,
    BREADTH_DEPTH_CHECK_PURPOSE, CLAIM_DRAFT_PROPOSAL_PURPOSE, EXPERT_SUGGESTION_PURPOSE,
    WORDING_CLARIFICATION_PURPOSE,
};
pub use ideapot_domain::automatic_questions::AutomaticRunStatus;
pub use ideapot_domain::connector::{
    connector_scope_stream_id, ActiveScopeGrant, ConnectorScopeEvent, ConnectorScopeGranted,
    ConnectorScopeRevoked, ConnectorScopeState, ScopeContradiction, WebScope, WebScopeError,
    CONNECTOR_SCOPE_NAMESPACE, MAX_ACTIVE_SCOPES,
};
pub use ideapot_domain::connector::{
    git_path_is_valid, git_repository_is_valid, path_prefix_permits, slack_channel_id_is_direct,
    slack_channel_id_is_valid, ChannelScope, ChannelScopeError, GitScope, GitScopeError,
    CHANNEL_SCOPE_HEADER, GIT_SCOPE_HEADER, MAX_GIT_PATH_CHARS,
};
pub use ideapot_domain::delivery::{
    decide_confirm_delivery, decide_export, decide_redelivery_link, delivery_stream_id,
    ConfirmDelivery, DeliveryError, DeliveryEvent, DeliveryState, ExportHandoff, ExportInput,
    ExportedItem, ExportedMeaning, HandoffDeliveryConfirmed, HandoffExported,
    HandoffRedeliveryLinked, LinkRedelivery, RedeliveryError, DELIVERY_NAMESPACE,
    MAX_EXPORT_INPUTS,
};
pub use ports::access::{
    AccessReadPort, NotificationPolicyReadPort, NotificationPolicySnapshot, SharingAdministrators,
    TopicAccessSnapshot,
};
pub use ports::acquisition::{
    AcquiredContent, AcquisitionError, AcquisitionPort, AcquisitionRequest,
};
pub use ports::ai_session::{
    fold_expert_exchange, fold_expert_request, fold_key_question_set, split_breadth_depth_checks,
    split_wording_clarifications, AdoptedKeyQuestionRecord, AiSessionReadPort, AiSessionView,
    AnswerLanguage, AreaImportance, BreadthDepthCheckOutput, BreadthDepthCheckRequest, CheckArea,
    ClarifiedField, CoverageFinding, CoverageLevel, ExpertExchangeEntry, ExpertExchangeRecord,
    ExpertRequestRecord, FollowUpQuestion, KeyQuestionSetRecord, MeaningChangePoint,
    MissingPerspective, ModelAnswer, ModelError, ModelPort, ModelRequest, PartialPerspective,
    ParticipantExpertExchanges, PerspectiveKind, PerspectiveTarget, ProposedKeyQuestion,
    RecordsUsed, SessionInsight, SessionProvenance, SessionSummary, SessionTurn, TopicAiContext,
    WordingClarificationOutput, WordingClarificationProposal, WordingClarificationRequest,
};
pub use ports::ai_session::{
    split_automatic_question_outputs, split_automatic_step_outputs, split_claim_drafts,
    AutomaticAnswerReview, AutomaticContextCheck, AutomaticModelQuestion, ClaimDraftModelCitation,
    ClaimDraftModelProposal, ExpertSuggestionItem, ExpertSuggestionProposal,
    AUTOMATIC_ANSWER_REVIEW_PREFIX, AUTOMATIC_CONTEXT_CHECK_PREFIX,
    AUTOMATIC_QUESTION_TOPIC_PREFIX, CLAIM_DRAFT_SOURCE_FRAME_PREFIX,
};
pub use ports::ai_session::{DataProcessingKeys, DataProcessingReadPort};
pub use ports::anchoring::{AnchorReceipt, AnchorRequest, AnchoringError, AnchoringPort};
pub use ports::automatic_questions::{AutomaticQuestionView, AutomaticRunView};
pub use ports::blob_store::{
    BlobEraserPort, BlobStoreError, BlobStoreIdentityPort, BlobStorePort, STORE_ID_NAME,
};
pub use ports::connector::{
    secret_forms, ConnectorCredentialPort, ConnectorFetchPort, ConnectorSecret,
    ConversationFetchOutcome, ConversationFetchRequest, CredentialProblem, FetchedBody,
    FetchedConversation, FetchedMessage, GitAt, GitDocument, GitFetchOutcome, GitFetchRequest,
    GitTrackOutcome, GitTrackRequest, GitTracked, PermittedChannelScopes, PermittedGitScopes,
    PermittedWebScopes, SecretFileName, SpeakerName, WebFetchOutcome, WebFetchRequest,
    MAX_SECRET_BYTES,
};
pub use ports::constitution_store::{ConstitutionStoreError, ConstitutionStorePort};
pub use ports::determinism::{ClockPort, IdPort, RngPort};
pub use ports::extraction::{position_marked, ExtractionOutcome, ExtractionPort, PositionUnit};
pub use ports::identity::{with_request_principal, IdentityPort, Principal, RequestIdentity};
pub use ports::ledger::LedgerReaderPort;
pub use ports::notification::{
    DeliveryStatus, FieldValue, NotificationBody, NotificationError, NotificationKind,
    NotificationPayload, NotificationPort,
};
pub use ports::persistence::{
    AttachmentReservation, AttachmentWrite, CommandExecutionGuard, CommitBatch, CommitPort,
    CommitReceipt, ContentEraserPort, ContentStorePort, ContentWrite, ErasedContent,
    ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, PortError, ProjectionSnapshot,
    ProjectionStorePort, ProjectionVersion, ProjectionWrite, ReservationState, TopicSnapshotGuard,
    TopicSnapshotGuardScope, TOPIC_PROJECTION_NAME,
};
pub use ports::progress::{JobProgress, NoProgress, StageHook};
pub use ports::projection::{
    ProjectionReadError, ProjectionReaderPort, ProjectionWriteError, ProjectionWriterPort,
};
pub use ports::recovery_record::{RecoveryRecordError, RecoveryRecordPort};
pub use ports::render::{
    ContentProvenance, ContentRenderPort, DiagramError, RenderError, RenderInput, RenderedOutput,
};
pub use ports::retention::{
    validate_label, Attestation, CopyKind, Gone, GoneEvidence, RetainedCopy, RetentionRecords,
    RetentionTrackerPort, MAX_LABEL_CHARS,
};
pub use ports::signing_key::{SignatureBytes, SigningError, SigningKeyPort, VerifyingKeyBytes};
pub use ports::topic::{TopicListItem, TopicListPort, TopicOpenResult};
pub use projections::{
    ArtifactListSummary, ArtifactSummary, CommentThreadSummary, ProjectionFold, REDUCER_VERSION,
};
pub use recovery_commit::RecordingCommitPort;
pub use services::access::{
    AccessResult, AccessService, AnswerAccess, EvidenceCandidate, EvidenceFilterResult,
};
pub use services::ai_session::{
    ask_question, ask_question_with_progress, compose_summary, compose_summary_with_progress,
    open_ai_session, raise_question_limit, record_insight, resume_ai_session,
    AiSessionCommandError, AiSessionCommandPorts, AiSessionModelPorts, AiSessionResult,
    AskQuestionRequest, ComposeSummaryRequest, RaiseQuestionLimitRequest, RecordInsightRequest,
};
pub use services::answer_receipt::{
    committed_output, holds_answer_body, into_reference, is_answer_command, AnswerReceipt,
    ANSWER_COMMANDS,
};
pub use services::artifact_generated::{
    generate_artifact, mark_artifact_official, update_artifact, ArtifactPorts, ArtifactService,
    GenerateArtifactReceipt, GenerateArtifactRequest, MarkArtifactReceipt, MarkArtifactRequest,
    UpdateArtifactReceipt, UpdateArtifactRequest,
};
pub use services::attention::{
    mark_attention_read, read_notification_settings, set_notification_settings,
    AttentionCommandPorts, AttentionError, AttentionReadPorts, AttentionService,
};
pub use services::automation_policy::{read_automation_limit_policy, AutomationPolicyError};
pub use services::blob_binding::{bind_blob_store, BindError, BindingState, BoundBlobEraser};
pub use services::blob_erasure::{
    erase_blobs, BlobErasure, BlobErasureReport, BlobState, BlobUnconfirmed, UploadErasure,
};
pub use services::breadth_depth::{
    check_breadth_depth, check_breadth_depth_with_progress, present_breadth_depth_checks,
    BreadthDepthAreaView, BreadthDepthCheckView, CheckBreadthDepthRequest, MissingMemberView,
};
pub use services::client_relay::{
    correct_client_statement, fold_client_relay, pose_client_question, record_client_answer,
    record_client_no_response, record_client_opinion, record_client_question_relayed,
    record_client_review, record_result_review_relay, supersede_client_statement,
    ClientCorrectionReceipt, ClientNoResponseReceipt, ClientOpinionReceipt,
    ClientQuestionRelayedReceipt, ClientRelayReceipt, ClientRelayService, ClientReviewOutcomeKind,
    ClientReviewReceipt, ClientReviewReplacesRequest, ClientSupersessionReceipt,
    CorrectClientStatementRequest, PoseClientQuestionRequest, RecordClientAnswerRequest,
    RecordClientNoResponseRequest, RecordClientOpinionRequest, RecordClientQuestionRelayedRequest,
    RecordClientReviewRequest, RecordResultReviewRelayRequest, ResultReviewRelayReceipt,
    SupersedeClientStatementRequest,
};
pub use services::concept::{
    add_meaning, correct_link, correct_meaning, correct_relation, create_concept, record_link,
    record_relation, retract_link, retract_relation, AddMeaningRequest, ConceptReceipt,
    ConceptService, CorrectLinkRequest, CorrectMeaningRequest, CorrectRelationRequest,
    CreateConceptRequest, LinkReceipt, RecordLinkRequest, RecordRelationRequest, RelationReceipt,
    RetractLinkRequest, RetractRelationRequest,
};
pub use services::connector::admission::{
    connector_admission, AdmissionPermit, AdmissionRefusal, ConnectorAdmission,
};
pub use services::connector::{
    adopt_online_material_version, compare_online_versions, conversation_events_only,
    conversation_sources, git_sources, import_online_material_again, online_sources,
    preview_conversation, preview_git_document, preview_online_material, refresh_online_material,
    register_conversation, register_git_document, register_online_material, render_conversation,
    version_kind_label, ConnectorPorts, RenderedConversation,
};
pub use services::connector_scope::{
    check_connector_scope_request, grant_connector_scope, read_connector_scopes,
    revoke_connector_scope, ConnectorScopeCommandPorts, ConnectorScopeError, ConnectorScopeOutcome,
    ConnectorScopeRequest, ScopeTarget,
};
pub use services::content_erasure::{
    erase_requested, ErasureReport, TargetErasure, TargetState, Unconfirmed,
};
pub use services::context_assembler::{
    ANSWER_LANGUAGE_INSTRUCTION_EN, ANSWER_LANGUAGE_INSTRUCTION_KO, BREADTH_DEPTH_ASSEMBLY_VERSION,
    BREADTH_DEPTH_PROMPT_PREFIX, WORDING_CLARIFICATION_ASSEMBLY_VERSION,
    WORDING_CLARIFICATION_INSTRUCTIONS, WORDING_CLARIFICATION_PROMPT_PREFIX,
};
pub use services::data_processing::{
    approve_data_processing, preview_data_processing, read_data_processing, revoke_data_processing,
    revoke_data_processing_approval, set_data_processing_approval, DataProcessingChange,
    DataProcessingCommandError, DataProcessingCommandPorts, DataProcessingPreview,
    DataProcessingView, MODEL_PROVIDER, MODEL_PURPOSE,
};
pub use services::deletion_completion::{
    assess, attest_inventory, confirm_copy_gone, ensure_request, register_copy, AssessError,
    Blocker, CopyError, CopyStatus, DeletionStatus, OutsideCopy, RecordState, Remaining,
};
pub use services::deletion_progress::{
    read_progress, remove_requested, retry_removal, DeletionProgressPorts, REMOVAL_PASS_LIMIT,
};
pub use services::deletion_targets::{
    Derivatives, RemovalKind, RemovalTarget, RemovalTargets, ReservedUpload, TraceStatus,
};
pub use services::delivery::{
    confirm_handoff_delivery, export_handoff, ConfirmHandoffDeliveryRequest, ExportHandoffRequest,
    HandoffDeliveryReceipt, HandoffExportReceipt, HandoffPorts, HandoffService,
};
pub use services::execution::{
    fold_executions, record_execution_progress, register_execution, state_execution_judgment,
    topic_owner, ExecutionReceipt, ExecutionService, ExecutionView, Executions, HeldView,
    JudgeView, JudgmentRequestView, ProgressView, RecordExecutionProgressRequest,
    RegisterExecutionRequest, StateExecutionJudgmentRequest, StatementView,
};
pub use services::expert_exchange::{
    answer_expert_request, decline_expert_request, withdraw_expert_answer, withdraw_expert_request,
    ExpertAnswerRequest, ExpertAnswerWithdrawalRequest, ExpertDeclineRequest, ExpertExchangePorts,
    ExpertRequestWithdrawalRequest,
};
pub use services::expert_request::{
    dispatch_expert_request, expert_requests, request_expert_clarification,
    ExpertClarificationRequest, ExpertRequestBlock, ExpertRequestDispatchRequest,
    ExpertRequestPorts, ExpertRequestSummary,
};
pub use services::expert_request_delivery::{
    ExpertCandidate, ExpertRequestDelivery, ExpertResponseSummary, IncomingExpertRequest,
    SentExpertRequest,
};
pub use services::expert_suggestion::{
    suggest_expert_recipients, ExpertRecipientSuggestion, SuggestExpertRecipientsRequest,
    SuggestedExpert, EXPERT_SUGGESTION_CANDIDATE_PREFIX,
};
pub use services::key_questions::{
    adopt_key_questions, AdoptKeyQuestionsPorts, AdoptKeyQuestionsRequest, KeyQuestionAdoption,
    KeyQuestionSelection, ProposalSource, SetStatus,
};
pub use services::official::{
    officialize_decision, OfficialContent, OfficialContentService, OfficialMemberRecord,
    OfficialRecord, OfficializationReceipt, OfficializeDecisionRequest,
};
pub use services::premise::{PremiseSourceKind, RecordedPremiseChange};
pub use services::reconsideration::{
    confirm_no_change_needed, fold_reconsiderations, official_agreement_state,
    ConfirmNoChangeRequest, NoChangeConfirmationView, NoChangeReceipt, OfficialAgreementState,
    ReconsiderationCauseView, ReconsiderationStatus, ReconsiderationView,
};
pub use services::reuse_candidates::ReuseCandidates;
pub use services::scope_objection::{
    fold_scope_objections, judge_scope_objection, participation_scope_view, raise_scope_objection,
    JudgeScopeObjectionRequest, ParticipationScopeView, RaiseScopeObjectionRequest,
    ScopeObjectionReceipt,
};
pub use services::topic_command::TopicCommandPorts;
pub use services::topic_membership::{
    handle_membership, MembershipAction, MembershipError, MembershipRequest, MembershipResult,
};
pub use services::topic_opening::{handle_open_topic, OpenTopicError, OpenTopicRequest};

pub use ideapot_domain::artifact::generated::{
    decide_generate, decide_mark, decide_regenerate, generated_artifact_stream_id,
    ArtifactVersionOfficialMarked, DraftGenerated, DraftOrigin, DraftPart, DraftPartsRegenerated,
    DraftRecord, DraftSection, GenerateDraft, GeneratedArtifactError, GeneratedArtifactEvent,
    GeneratedArtifactKind, GeneratedArtifactState, LineageEntry, LineageSource, LineageState,
    MarkRecord, MarkVersion, OfficialBasis, OmissionKind, PartBasis, PartCause, PartCauseKind,
    RegenerateParts, DRAFT_SECTIONS, GENERATED_ARTIFACT_KINDS, GENERATED_ARTIFACT_NAMESPACE,
    MAX_LINEAGE_ENTRIES, MAX_PART_CAUSES,
};
pub use ideapot_domain::cause::{ChangeCause, ChangeCauseKind, ChangeTarget};
pub use ideapot_domain::claim::{
    ClaimRecorded, ClaimRelated, ClaimReviewed, ClientStatementCitation, ContributionForm,
    EpistemicState, MaterialCitation, ObjectionPositionMaintained, ObjectionRaised,
    ObjectionResolved, ObjectionStatus, RelationKind,
};
pub use ideapot_domain::client_relay::{
    authorize_correction, check_context_marks, cite_statements, client_relay_stream_id,
    context_cause, decide_correct, decide_record_no_response, decide_record_opinion,
    decide_record_relay, decide_record_result_relay, decide_record_review, decide_supersede,
    result_relay_currency, review_context_cause, revision_advances, revision_cause, ClientChannel,
    ClientContextFacts, ClientContextMark, ClientContextTarget, ClientNoResponseRecorded,
    ClientQuestionPosed, ClientQuestionRelayed, ClientQuestionStatus, ClientRelayError,
    ClientRelayEvent, ClientRelayState, ClientReviewOutcome, ClientReviewRecorded,
    ClientReviewReplaces, ClientRevisionFacts, ClientStatementCorrected, ClientStatementKind,
    ClientStatementRecorded, ClientWording, CorrectClientStatement, CorrectionRecord,
    CurrentOfficialFacts, NoResponseRecord, PoseClientQuestion, QuestionRecord, RecordClientAnswer,
    RecordClientNoResponse, RecordClientOpinion, RecordClientQuestionRelayed, RecordClientReview,
    RecordResultReviewRelay, RelayRecord, RelayedOfficialStanding, ResultRelayCurrency,
    ResultRelayRecord, ResultReviewRelayed, ReviewEvidenceFacts, ReviewRecord, StatementCite,
    StatementRecord, SupersedeClientStatement, CLIENT_RELAY_NAMESPACE, MAX_CITED_STATEMENTS,
    MAX_CONTEXT_TARGETS, SOURCE_TIME_LEEWAY_MICROS,
};
pub use ideapot_domain::concept::{
    concept_stream_id, decide_add_meaning, decide_correct_meaning, decide_create, AddMeaning,
    ConceptCreated, ConceptError, ConceptEvent, ConceptRecord, ConceptSource, ConceptState,
    CorrectMeaning, CreateConcept, MeaningAdded, MeaningCorrected, MeaningRecord, MeaningVersion,
    CONCEPT_NAMESPACE, MAX_SOURCES,
};
pub use ideapot_domain::concept::{
    decide_correct_link, decide_correct_relation, decide_record_link, decide_record_relation,
    decide_retract_link, decide_retract_relation, CorrectLink, CorrectRelation, LinkRecord,
    LinkTarget, LinkTargetIdentity, LinkVersion, MeaningEnd, MeaningLinkCorrected,
    MeaningLinkRecorded, MeaningLinkRetracted, RecordLink, RecordRelation, RelationCorrected,
    RelationRecord, RelationRecorded, RelationRetracted, RelationType, RelationVersion,
    RetractLink, RetractRelation, Retraction,
};
pub use ideapot_domain::source::{
    git_format_for_path, git_location_body, original_kind, parse_git_location,
    signature_media_type, slack_ts_is_valid, version_is_unconfirmed, ConnectorIssue, ConnectorKind,
    ConnectorSource, ConnectorVersion, ConversationScope, ConversationSource, ConversationUnit,
    ExtractionIssue, ExtractionState, GitObjectId, GitPin, GitReference, GitSource, InputChannel,
    MaterialAccessLost, MaterialAccessRestored, MaterialAttachment, MaterialAudience,
    MaterialDeletionRequested, MaterialRegistered, MaterialRevised, MaterialUpstreamChanged,
    MaterialWithdrawn, OfflineKind, OfflineRecord, OnlineFormat, ReviewedAtSource, SourceBoundary,
    DOCX_MEDIA_TYPE, IMAGE_MEDIA_TYPES, JPEG_MEDIA_TYPE, PDF_MEDIA_TYPE, PNG_MEDIA_TYPE,
    WEBP_MEDIA_TYPE,
};
pub use ideapot_domain::topic::scope_objection::{
    scope_objection_stream_id, JudgeScopeObjection, ObjectionRecord, RaiseScopeObjection,
    RequiredParties, ScopeJudgment, ScopeJudgmentRef, ScopeObjectionError, ScopeObjectionEvent,
    ScopeObjectionJudged, ScopeObjectionRaised, ScopeObjectionResolved, ScopeObjectionsState,
    ScopeOutcome, ScopePending,
};
pub use ideapot_domain::topic::{
    TopicContextAdvanced, TopicInvariantProposed, TopicInvariantRevised, TopicProfileRevised,
    TopicPurposeRevised,
};
pub use ideapot_kernel::blob::{BlobKey, BlobRef, ContentDigest};
pub use ports::workbench::{WorkbenchReadPort, WorkbenchSnapshot};
pub use services::agreement::{handle_agreement, TopicAgreementService};
pub use services::claim_drafts::{
    present_claim_drafts, suggest_claim_draft_with_progress, SuggestClaimDraftRequest,
};
pub use services::sharing::{
    handle_share_items, handle_stop_sharing, ShareItemsPorts, SharingError, SharingService,
    StopSharingPorts,
};
pub use services::understanding::{
    handle_understanding, TopicUnderstandingService, UnderstandingReads,
};
pub use services::wording_clarification::{
    present_wording_clarifications, suggest_wording_clarification,
    suggest_wording_clarification_with_progress, SuggestWordingClarificationRequest,
    WordingClarificationView,
};
pub use services::workbench::{
    handle_workbench, TopicWorkbenchService, WorkbenchCommandPorts, WorkbenchError,
};
