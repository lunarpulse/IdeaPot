// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Backend-neutral atomic persistence contracts.

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use ideapot_kernel::{blob::BlobKey, LedgerPosition, Uuid};

use crate::{ContentRef, MaterialAttachment, RecordedDomainEvent};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PortError {
    Conflict,
    NotFound,
    Unavailable(String),
    Denied,
}

impl core::fmt::Display for PortError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Conflict => f.write_str("operation conflicts with prior state"),
            Self::NotFound => f.write_str("required persistence target not found"),
            Self::Unavailable(_) => f.write_str("persistence unavailable"),
            Self::Denied => f.write_str("persistence access denied"),
        }
    }
}

impl std::error::Error for PortError {}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentWrite {
    pub reference: ContentRef,
    pub body: String,
}

/// Attachment metadata for a material version registered or revised in the
/// same batch. Backends record it per `(material_id, version)` in the same
/// transaction as the events; the bytes were already stored through the
/// `BlobStorePort`. An existing `(material_id, version)` is a `Conflict`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentWrite {
    pub material_id: Uuid,
    /// Material version the original belongs to (1 for the registration).
    pub version: u64,
    pub topic_id: Uuid,
    pub attachment: MaterialAttachment,
}

/// AD-12 upload reservation lifecycle: `Reserved` → `Committed` when a
/// registration commits it before expiry, or `Reserved` → `Reclaiming` →
/// `Reclaimed` when cleanup claims it after expiry. The commit of a
/// `MaterialDeletionRequested` also moves every `Reserved` row whose
/// `target_material_id` is the requested material to `Reclaiming`, so a later
/// revision commit with that key is refused. Committed and reclaimed rows are
/// kept for audit and rerun decisions.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ReservationState {
    Reserved,
    Committed,
    Reclaiming,
    Reclaimed,
}

/// One upload reservation: the blob key a principal may register in a topic
/// until `expires_at_micros`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AttachmentReservation {
    pub key: BlobKey,
    pub principal_id: Uuid,
    pub topic_id: Uuid,
    pub state: ReservationState,
    pub reserved_at_micros: i64,
    pub expires_at_micros: i64,
    /// The material a revision upload is for; `None` for registration
    /// uploads and API uploads that name none. Set only from an explicit
    /// request, never inferred from the principal or the topic. A commit that
    /// attaches this key to another material is a `Conflict`.
    pub target_material_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExpectedStreamVersion {
    pub stream_id: Uuid,
    pub version: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct IdempotencyKey {
    pub principal_id: Uuid,
    pub command_type: String,
    pub scope_marker: String,
    pub key: Uuid,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IdempotencyRecord {
    pub key: IdempotencyKey,
    pub request_digest: [u8; 32],
    pub result_bytes: Vec<u8>,
}
/// AD-2 atomic snapshot guard. `All` guards every event attributed to the
/// topic. `MaterialGrants` guards only grants that can reveal the viewer's
/// selected historical AI evidence; unrelated hidden revisions stay private.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TopicSnapshotGuard {
    pub topic_id: Uuid,
    pub snapshot_position: LedgerPosition,
    pub scope: TopicSnapshotGuardScope,
    /// Any approval or withdrawal of `approval_key` for `topic_id` committed
    /// after this position trips the guard, independent of the stream it is
    /// recorded on. Approvals of other keys never do.
    pub approval_position: Option<LedgerPosition>,
    /// `(provider, purpose)` of the approval key watched with
    /// `approval_position`; set together with it.
    pub approval_key: Option<(String, String)>,
    /// A `MaterialDeletionRequested` of any of `deletion_roots` for
    /// `topic_id` committed after this position trips the guard, wherever the
    /// material's stream is and whoever can read it. Requests of other
    /// materials and revisions of a root never do; set together with
    /// `deletion_roots`.
    pub deletion_position: Option<LedgerPosition>,
    /// Provenance roots watched with `deletion_position`.
    pub deletion_roots: BTreeSet<Uuid>,
    /// A claim recorded or reviewed after this position that cites any of
    /// `cited_statements` of `topic_id` trips the guard, wherever the claim's
    /// stream is. Claims that cite other statements or none never do; set
    /// together with `cited_statements`.
    pub citation_position: Option<LedgerPosition>,
    /// Client statements watched with `citation_position`.
    pub cited_statements: BTreeSet<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TopicSnapshotGuardScope {
    All,
    MaterialGrants {
        recipient_id: Uuid,
        material_ids: BTreeSet<Uuid>,
    },
    /// No topic-scoped match; only the approval, deletion and citation
    /// watches are checked.
    ApprovalOnly,
}

impl TopicSnapshotGuard {
    pub fn for_topic(topic_id: Uuid, snapshot_position: LedgerPosition) -> Self {
        Self {
            topic_id,
            snapshot_position,
            scope: TopicSnapshotGuardScope::All,
            approval_position: None,
            approval_key: None,
            deletion_position: None,
            deletion_roots: BTreeSet::new(),
            citation_position: None,
            cited_statements: BTreeSet::new(),
        }
    }

    pub fn material_grants(
        topic_id: Uuid,
        snapshot_position: LedgerPosition,
        recipient_id: Uuid,
        material_ids: BTreeSet<Uuid>,
    ) -> Self {
        Self {
            topic_id,
            snapshot_position,
            scope: TopicSnapshotGuardScope::MaterialGrants {
                recipient_id,
                material_ids,
            },
            approval_position: None,
            approval_key: None,
            deletion_position: None,
            deletion_roots: BTreeSet::new(),
            citation_position: None,
            cited_statements: BTreeSet::new(),
        }
    }

    pub fn approval_only(
        topic_id: Uuid,
        provider: &str,
        purpose: &str,
        approval_position: LedgerPosition,
    ) -> Self {
        Self {
            topic_id,
            snapshot_position: approval_position,
            scope: TopicSnapshotGuardScope::ApprovalOnly,
            approval_position: Some(approval_position),
            approval_key: Some((provider.to_owned(), purpose.to_owned())),
            deletion_position: None,
            deletion_roots: BTreeSet::new(),
            citation_position: None,
            cited_statements: BTreeSet::new(),
        }
    }

    /// Only the claims citing one of `statements` of `topic_id` that are
    /// recorded or reviewed after `position`: a correction or later statement
    /// judged on a snapshot without them must not commit over them.
    pub fn statement_citations(
        topic_id: Uuid,
        position: LedgerPosition,
        statements: BTreeSet<Uuid>,
    ) -> Self {
        Self {
            topic_id,
            snapshot_position: position,
            scope: TopicSnapshotGuardScope::ApprovalOnly,
            approval_position: None,
            approval_key: None,
            deletion_position: None,
            deletion_roots: BTreeSet::new(),
            citation_position: Some(position),
            cited_statements: statements,
        }
    }

    /// Whether `event` records or reviews a claim of this guard's topic that
    /// cites a watched statement.
    pub fn matches_statement_citation(&self, event: &crate::DomainEvent) -> bool {
        let (topic_id, cited) = match event {
            crate::DomainEvent::ClaimRecorded(recorded) => {
                (recorded.topic_id, recorded.interprets.as_deref())
            }
            crate::DomainEvent::ClaimReviewed(reviewed) => {
                (reviewed.topic_id, reviewed.interprets.as_deref())
            }
            _ => return false,
        };
        topic_id == self.topic_id
            && cited.is_some_and(|cited| {
                cited
                    .iter()
                    .any(|citation| self.cited_statements.contains(&citation.statement_id))
            })
    }

    /// Also fence the deletion requests of `roots` committed after
    /// `position`. No roots leaves the guard unchanged.
    pub fn with_deletion_roots(mut self, position: LedgerPosition, roots: BTreeSet<Uuid>) -> Self {
        if roots.is_empty() {
            return self;
        }
        self.deletion_position = Some(position);
        self.deletion_roots = roots;
        self
    }

    /// Whether `event` asks to delete a root this guard watches.
    pub fn matches_deletion_request(&self, event: &crate::DomainEvent) -> bool {
        let crate::DomainEvent::MaterialDeletionRequested(requested) = event else {
            return false;
        };
        requested.topic_id == self.topic_id && self.deletion_roots.contains(&requested.material_id)
    }

    pub fn with_approval(
        mut self,
        provider: &str,
        purpose: &str,
        position: LedgerPosition,
    ) -> Self {
        self.approval_position = Some(position);
        self.approval_key = Some((provider.to_owned(), purpose.to_owned()));
        self
    }

    /// Whether `event` approves or withdraws the key this guard watches.
    pub fn matches_approval_key(&self, event: &crate::DomainEvent) -> bool {
        let Some((provider, purpose)) = &self.approval_key else {
            return false;
        };
        match event {
            crate::DomainEvent::DataProcessingApprovalSet(set) => {
                set.topic_id == self.topic_id
                    && &set.provider == provider
                    && &set.purpose == purpose
            }
            crate::DomainEvent::DataProcessingApprovalRevoked(revoked) => {
                revoked.topic_id == self.topic_id
                    && &revoked.provider == provider
                    && &revoked.purpose == purpose
            }
            _ => false,
        }
    }

    /// Backends call this only for events committed after the snapshot, under
    /// their atomic write-ordering barrier. No source bodies or versions enter
    /// this guard: gaining access, not hidden source activity, is the conflict.
    pub fn matches_material_grant(&self, event: &crate::DomainEvent) -> bool {
        let TopicSnapshotGuardScope::MaterialGrants {
            recipient_id,
            material_ids,
        } = &self.scope
        else {
            return false;
        };
        let crate::DomainEvent::ItemShared(shared) = event else {
            return false;
        };
        let crate::SharedItem::Material { material_id } = &shared.item else {
            return false;
        };
        shared.topic_id == self.topic_id
            && shared.recipients.contains(recipient_id)
            && material_ids.contains(material_id)
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitBatch {
    /// Expected versions for every stream read or written by the command.
    pub expected_versions: Vec<ExpectedStreamVersion>,
    /// Topic-scoped snapshot guard (AD-2): `None` opts out.
    pub topic_guard: Option<TopicSnapshotGuard>,
    pub events: Vec<RecordedDomainEvent>,
    pub content_writes: Vec<ContentWrite>,
    pub attachment_writes: Vec<AttachmentWrite>,
    /// AD-12 judgment time for `attachment_writes`: each attachment's
    /// reservation must be `Reserved`, unexpired at this instant
    /// (`expires_at_micros > t`), belong to the batch principal and the
    /// write's topic, and have no `target_material_id` other than the write's
    /// material; the commit turns it `Committed` in the same
    /// transaction, otherwise the whole batch is a `Conflict`. A batch with
    /// attachment writes and no judgment time is a `Conflict`.
    pub reservation_judged_at_micros: Option<i64>,
    pub idempotency: IdempotencyRecord,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CommitReceipt {
    pub result_bytes: Vec<u8>,
    pub sequence_numbers: Vec<LedgerPosition>,
    /// Opaque tokens for the committed event positions.
    pub cursor_tokens: Vec<String>,
}

/// Opaque RAII token; dropping it releases the scoped command identity lock.
pub trait CommandExecutionGuard: Send {}

/// Atomically verifies all expected versions and commits events, content and idempotency.
#[async_trait]
pub trait CommitPort: Send + Sync {
    async fn acquire_command_guard(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError>;

    /// Acquires a model dispatch gate: a command guard that is taken while the
    /// caller already holds a command guard, so a bounded backend must not
    /// draw it from the pool of the command guards. The default is for ports
    /// whose guards are unbounded.
    async fn acquire_dispatch_gate(
        &self,
        key: &IdempotencyKey,
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError> {
        self.acquire_command_guard(key).await
    }

    async fn lookup_idempotent(
        &self,
        key: &IdempotencyKey,
        request_digest: [u8; 32],
    ) -> Result<Option<CommitReceipt>, PortError>;

    async fn commit(&self, batch: CommitBatch) -> Result<CommitReceipt, PortError>;

    /// Reads, without writing, whether a commit with this guard and these
    /// expected stream versions would still pass its snapshot checks: the
    /// same version comparison and guard evaluation `commit` makes before it
    /// writes. `Conflict` when it would not. A model call re-checks it
    /// before the provider is entered, so a deletion request or a share stop
    /// committed after the admission reaches no provider. There is no
    /// default: a wrapper forwards it to its inner store.
    ///
    /// On success it returns a held guard that excludes every ledger commit
    /// of the store (the same barrier a commit takes) until it is dropped, so
    /// the caller can enter the provider before anything commits after the
    /// check. The caller keeps it only across the first poll of the provider
    /// future, never across the response await, and takes no ledger write
    /// while holding it. Dropping the guard, on any path, releases it. A
    /// failed check holds nothing.
    async fn verify_snapshot(
        &self,
        topic_guard: Option<&TopicSnapshotGuard>,
        expected_versions: &[ExpectedStreamVersion],
    ) -> Result<Box<dyn CommandExecutionGuard>, PortError>;

    /// Whether every restricting batch committed through this port is first
    /// appended to a verified recovery record. A command whose restriction
    /// must not exist unrecorded (the deletion request) is refused, before any
    /// write, by a port that does not.
    fn records_restrictions(&self) -> bool {
        false
    }
}

/// Version-aware content reads; writes share the CommitPort transaction.
#[async_trait]
pub trait ContentStorePort: Send + Sync {
    async fn get(&self, reference: &ContentRef) -> Result<Option<String>, PortError>;

    /// Attachment metadata committed for version `version` of `material_id`, if any.
    async fn attachment(
        &self,
        material_id: Uuid,
        version: u64,
    ) -> Result<Option<MaterialAttachment>, PortError>;

    /// Records a new `Reserved` reservation before the blob upload. An
    /// existing key is a `Conflict`; a state other than `Reserved` is rejected.
    async fn reserve_attachment(
        &self,
        reservation: &AttachmentReservation,
    ) -> Result<(), PortError>;

    /// Cleanup claim: returns up to `limit` reservations in `Reclaiming`.
    /// Rows left `Reclaiming` by an interrupted pass come first; the rest are
    /// `Reserved` rows with `expires_at_micros <= now_micros`, switched to
    /// `Reclaiming` by a conditional update that is mutually exclusive with
    /// the commit transition. The claim is durable when this returns.
    async fn claim_expired_reservations(
        &self,
        now_micros: i64,
        limit: u32,
    ) -> Result<Vec<AttachmentReservation>, PortError>;

    /// `Reclaiming` → `Reclaimed` after the blob is gone. Already `Reclaimed`
    /// succeeds; any other state or an unknown key is a `Conflict`.
    async fn finish_reclaim(&self, key: &BlobKey) -> Result<(), PortError>;

    /// The reservation recorded for `key`, if any.
    async fn reservation(&self, key: &BlobKey) -> Result<Option<AttachmentReservation>, PortError>;

    /// Records, durably and before the put is sent, that a put under `key`
    /// may be in flight and its outcome is not yet known. The writer calls
    /// [`ContentStorePort::settle_upload_put`] once it has learned the
    /// outcome; a writer that dies in between leaves the record behind, and
    /// the removal of the key's material is then never confirmed
    /// ([`ContentEraserPort::unsettled_uploads`]). An unknown key is a
    /// `Conflict`; recording twice is idempotent. A port that does not keep
    /// the record (a test double) never reports an unsettled upload.
    async fn begin_upload_put(&self, _key: &BlobKey) -> Result<(), PortError> {
        Ok(())
    }

    /// The writer learned the outcome of its put under `key`: the record of
    /// [`ContentStorePort::begin_upload_put`] is removed. Idempotent.
    async fn settle_upload_put(&self, _key: &BlobKey) -> Result<(), PortError> {
        Ok(())
    }
}

/// One stored body that was removed on a deletion request: the reference and
/// the request that removed it. Ids only; the body is gone.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ErasedContent {
    pub reference: ContentRef,
    pub cause_event_id: Uuid,
}

/// The deleting side of the content store (AD-4, AD-12): the stored body of a
/// reference is removed from the backend itself, and its id stays behind as
/// an erasure record so a read can tell an erased body from a lost one and no
/// later commit can write that reference again. It extends
/// [`ContentStorePort`] instead of widening it: only the role that carries out
/// a deletion holds it.
#[async_trait]
pub trait ContentEraserPort: ContentStorePort {
    /// Removes the body of every reference in `references` and records each as
    /// erased by the request `cause_event_id`, in one transaction: either all
    /// of them are gone or none is. A reference that is already erased or was
    /// never stored succeeds (the earlier record keeps its cause), so a retry
    /// after any failure reaches the same state.
    ///
    /// The same transaction also rewrites every stored `AskQuestion` or
    /// `ComposeSummary` receipt that still holds the body of one of these
    /// references as an inline answer (a receipt of an earlier release) into
    /// its reference-only form, so no stored receipt keeps the text. A
    /// receipt that holds an answer whose output cannot be attributed to
    /// exactly one committed output fails the call and changes nothing; every
    /// other receipt keeps its bytes.
    async fn erase(&self, cause_event_id: Uuid, references: &[ContentRef])
        -> Result<(), PortError>;

    /// The subset of `references` that a stored `AskQuestion` or
    /// `ComposeSummary` receipt still holds as an inline answer body. Read
    /// only. `Err(PortError::Unavailable(_))` when some inline-answer receipt
    /// exists whose output cannot be attributed to exactly one committed
    /// output: nothing can then be said about any reference.
    async fn answer_receipt_bodies(
        &self,
        references: &[ContentRef],
    ) -> Result<Vec<ContentRef>, PortError>;

    /// The subset of `references` that carries an erasure record.
    async fn erased(&self, references: &[ContentRef]) -> Result<Vec<ErasedContent>, PortError>;

    /// Every reservation whose `target_material_id` is `material_id` and
    /// whose state is not `Committed` (a committed one is a ledger revision
    /// and its key is listed from the ledger). Explicit links only: another
    /// material's, an untargeted and a committed reservation never appear.
    async fn reserved_uploads(
        &self,
        material_id: Uuid,
    ) -> Result<Vec<AttachmentReservation>, PortError>;

    /// The keys among `reserved_uploads(material_id)` whose put began and
    /// whose writer never settled it ([`ContentStorePort::begin_upload_put`]
    /// without [`ContentStorePort::settle_upload_put`]): the store may still
    /// apply that put, so the key's absence is not final, ever.
    async fn unsettled_uploads(&self, _material_id: Uuid) -> Result<Vec<BlobKey>, PortError> {
        Ok(Vec::new())
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ProjectionVersion {
    pub generation: u64,
    pub checkpoint: LedgerPosition,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectionWrite {
    Put { key: String, state: Vec<u8> },
    Remove { key: String },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProjectionSnapshot {
    pub version: ProjectionVersion,
    pub states: BTreeMap<String, Vec<u8>>,
}

/// Reserved `ProjectionStorePort` name for the disposable topic·access·AI
/// read projections (story 2.7, Q1=C). Its `ProjectionVersion::checkpoint` is
/// the global ledger position through which the projection family has been
/// folded; the keyed-state entries stay empty because the family's states are
/// the backend's relational projection tables. A rebuild resets the
/// checkpoint and refolds exclusively from hash-verified recorded rows.
pub const TOPIC_PROJECTION_NAME: &str = "topic_projection";

/// Version and keyed states are read and published atomically. An unpublished
/// name has version (0, 0). Invalid transitions leave all state unchanged.
/// Incremental publication preserves generation and strictly advances checkpoint;
/// rebuilding increments generation and may retain checkpoint to replace state
/// without new ledger input. Every successful publication changes the version.
#[async_trait]
pub trait ProjectionStorePort: Send + Sync {
    async fn read(&self, name: &str, keys: &[String]) -> Result<ProjectionSnapshot, PortError>;

    /// Requires the expected version, unchanged generation and nondecreasing checkpoint.
    async fn publish_incremental(
        &self,
        name: &str,
        expected: ProjectionVersion,
        next: ProjectionVersion,
        writes: Vec<ProjectionWrite>,
    ) -> Result<(), PortError>;

    /// Requires the expected version, generation + 1 and nondecreasing checkpoint.
    async fn publish_rebuild(
        &self,
        name: &str,
        expected: ProjectionVersion,
        next: ProjectionVersion,
        states: BTreeMap<String, Vec<u8>>,
    ) -> Result<(), PortError>;
}

/// The topic named by this fact. Ordinary streams retain their first topic
/// attribution. Artifact links/impacts are per-fact, multi-topic associations;
/// reads must strip imported bodies and other-topic facts before returning them.
/// Sharing policy streams are separate ledger dependencies, never workbench
/// streams, including defaults whose scope names a topic.
pub fn workbench_topic_of(event: &crate::DomainEvent) -> Option<Uuid> {
    use crate::DomainEvent;
    match event {
        DomainEvent::TopicOpened(event) => Some(event.topic_id),
        DomainEvent::TopicMemberAdmitted(event) => Some(event.topic_id),
        DomainEvent::TopicMemberRemoved(event) => Some(event.topic_id),
        DomainEvent::TopicMemberRelated(event) => Some(event.topic_id),
        DomainEvent::TopicPurposeRevised(event) => Some(event.topic_id),
        DomainEvent::TopicProfileRevised(event) => Some(event.topic_id),
        DomainEvent::TopicInvariantProposed(event) => Some(event.topic_id),
        DomainEvent::TopicInvariantRevised(event) => Some(event.topic_id),
        DomainEvent::ArtifactLinkedToTopic(event) => Some(event.topic_id),
        DomainEvent::ArtifactImpactRecorded(event) => Some(event.topic_id),
        DomainEvent::TopicKeyQuestionPosed(event) => Some(event.topic_id),
        DomainEvent::AlignmentRecorded(event) => Some(event.topic_id),
        DomainEvent::AlignmentInvalidated(event) => Some(event.topic_id),
        DomainEvent::TopicContextAdvanced(event) => Some(event.topic_id),
        DomainEvent::MaterialRevised(event) => Some(event.topic_id),
        DomainEvent::MaterialWithdrawn(event) => Some(event.topic_id),
        DomainEvent::MaterialDeletionRequested(event) => Some(event.topic_id),
        DomainEvent::MaterialAccessLost(event) => Some(event.topic_id),
        DomainEvent::MaterialUpstreamChanged(event) => Some(event.topic_id),
        DomainEvent::MaterialAccessRestored(event) => Some(event.topic_id),
        DomainEvent::StanceRecorded(event) => Some(event.topic_id),
        DomainEvent::DecisionProposed(event) => Some(event.topic_id),
        DomainEvent::DecisionRevised(event) => Some(event.topic_id),
        DomainEvent::DecisionStatementRecorded(event) => Some(event.topic_id),
        DomainEvent::DecisionOfficialized(event) => Some(event.topic_id),
        DomainEvent::Execution(event) => Some(event.topic_id()),
        DomainEvent::Reconsideration(event) => Some(event.topic_id()),
        DomainEvent::ScopeObjection(event) => Some(event.topic_id()),
        DomainEvent::ClientRelay(event) => Some(event.topic_id()),
        DomainEvent::GeneratedArtifact(event) => Some(event.topic_id()),
        DomainEvent::Concept(event) => Some(event.topic_id()),
        DomainEvent::Delivery(event) => Some(event.topic_id()),
        DomainEvent::ConnectorScope(event) => Some(event.topic_id()),
        DomainEvent::MaterialRegistered(event) => Some(event.topic_id),
        DomainEvent::ItemShared(event) => Some(event.topic_id),
        DomainEvent::ShareStopped(event) => Some(event.topic_id),
        DomainEvent::ClaimRecorded(event) => Some(event.topic_id),
        DomainEvent::ClaimReviewed(event) => Some(event.topic_id),
        DomainEvent::ClaimRelated(event) => Some(event.topic_id),
        DomainEvent::ObjectionRaised(event) => Some(event.topic_id),
        DomainEvent::ObjectionPositionMaintained(event) => Some(event.topic_id),
        DomainEvent::ObjectionResolved(event) => Some(event.topic_id),
        DomainEvent::AiSession(_)
        | DomainEvent::ExpertExchange(_)
        | DomainEvent::Notification(_)
        | DomainEvent::AnchorReceiptRecorded(_)
        | DomainEvent::ArtifactImported(_)
        | DomainEvent::ArtifactVersionCreated(_)
        | DomainEvent::CommentAdded(_)
        | DomainEvent::CommentAnchored(_)
        | DomainEvent::ConstitutionAmended(_)
        | DomainEvent::ConstitutionGenesis(_)
        | DomainEvent::DataProcessingApproved(_)
        | DomainEvent::DataProcessingApprovalSet(_)
        | DomainEvent::DataProcessingApprovalRevoked(_)
        | DomainEvent::SharingAdminDesignated(_)
        | DomainEvent::SharingAdminRevoked(_)
        | DomainEvent::SharingDefaultSet(_)
        | DomainEvent::RoundOpened(_) => None,
    }
}
