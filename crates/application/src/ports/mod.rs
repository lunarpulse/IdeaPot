// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Port traits — the inward-facing contracts adapters implement.

pub mod access;
pub mod acquisition;
pub mod ai_session;
pub mod anchoring;
pub mod authorization_filter;
pub mod automatic_questions;
pub mod blob_store;
pub mod change_feed;
pub mod connector;
pub mod constitution_store;
pub mod cursor;
pub use cursor::CursorTokenPort;
pub mod delivery_fault;
pub mod determinism;
pub mod extraction;
pub mod identity;
pub mod ledger;
pub mod notification;
pub mod persistence;
pub mod presence;
pub mod progress;
pub mod projection;
pub mod realtime;
pub mod recovery_record;
pub mod render;
pub mod retention;
pub mod signing_key;
pub mod topic;
pub mod workbench;
pub use workbench::{WorkbenchReadPort, WorkbenchSnapshot};

pub use access::{
    AccessReadPort, NotificationPolicyReadPort, NotificationPolicySnapshot, SharingAdministrators,
    TopicAccessSnapshot,
};
pub use acquisition::{AcquiredContent, AcquisitionError, AcquisitionPort, AcquisitionRequest};
pub use ai_session::{
    AiSessionReadPort, AiSessionView, AutomaticAnswerReview, AutomaticContextCheck,
    AutomaticModelQuestion, ExpertExchangeEntry, ExpertExchangeRecord, FollowUpQuestion,
    MissingPerspective, ModelAnswer, ModelError, ModelPort, ModelRequest, PartialPerspective,
    ParticipantExpertExchanges, PerspectiveKind, PerspectiveTarget, SessionTurn, TopicAiContext,
    AUTOMATIC_ANSWER_REVIEW_PREFIX, AUTOMATIC_CONTEXT_CHECK_PREFIX,
    AUTOMATIC_QUESTION_TOPIC_PREFIX,
};
pub use ai_session::{DataProcessingKeys, DataProcessingReadPort};
pub use anchoring::{AnchorReceipt, AnchorRequest, AnchoringError, AnchoringPort};
pub use authorization_filter::{AuthorizationFilterError, AuthorizationFilterPort};
pub use blob_store::{
    BlobEraserPort, BlobStoreError, BlobStoreIdentityPort, BlobStorePort, STORE_ID_NAME,
};
pub use change_feed::{ChangeDoorbell, ChangeFeedError, ChangeFeedPort};
pub use constitution_store::{ConstitutionStoreError, ConstitutionStorePort};
pub use delivery_fault::{DeliveryAttempt, DeliveryFault, DeliveryFaultPort};
pub use determinism::{ClockPort, IdPort, RngPort};
pub use extraction::{position_marked, ExtractionOutcome, ExtractionPort, PositionUnit};
pub use ideapot_kernel::EpistemicTier;
pub use identity::{IdentityPort, Principal};
pub use ledger::{
    AppendResult, LedgerReaderPort, LedgerVerificationReadPort, LedgerVerifyError,
    LedgerWriteError, LedgerWriterPort, StreamCheckpointRead, StreamCheckpointReadError,
    StreamCheckpointReadPort,
};
pub use notification::{
    DeliveryStatus, FieldValue, NotificationBody, NotificationError, NotificationKind,
    NotificationPayload, NotificationPort,
};
pub use persistence::{
    workbench_topic_of, AttachmentReservation, AttachmentWrite, CommandExecutionGuard, CommitBatch,
    CommitPort, CommitReceipt, ContentEraserPort, ContentStorePort, ContentWrite, ErasedContent,
    ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, PortError, ProjectionSnapshot,
    ProjectionStorePort, ProjectionVersion, ProjectionWrite, ReservationState, TopicSnapshotGuard,
    TopicSnapshotGuardScope, TOPIC_PROJECTION_NAME,
};
pub use presence::{PresenceBusPort, PresenceEntry, PresenceError, PresencePort, PresenceSnapshot};
pub use progress::{JobProgress, NoProgress, StageHook};
pub use projection::{
    ProjectionReadError, ProjectionReaderPort, ProjectionWriteError, ProjectionWriterPort,
};
pub use realtime::{EventScope, ReplayBatch, ReplayGapError, SequencedEvent};
pub use recovery_record::{RecoveryRecordError, RecoveryRecordPort};
pub use render::{
    ContentProvenance, ContentRenderPort, DiagramError, RenderError, RenderInput, RenderedOutput,
};
pub use retention::{
    validate_label, Attestation, CopyKind, Gone, GoneEvidence, RetainedCopy, RetentionRecords,
    RetentionTrackerPort,
};
pub use signing_key::{SignatureBytes, SigningError, SigningKeyPort, VerifyingKeyBytes};
pub use topic::{TopicListItem, TopicListPort, TopicOpenResult};
