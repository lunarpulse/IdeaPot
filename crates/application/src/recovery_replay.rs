// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Recovery gate and replay (13.18).
//!
//! # Gate
//!
//! [`gate`] reads the whole recovery record and proves it: every segment
//! decodes and digest-checks, the chain is unbroken from the installation's
//! genesis, and (given the head the operator recorded at backup time) the
//! record is not older than, or forked from, that head. Every failure is a
//! [`GateError`] with a stable process exit code; nothing is "partially
//! proven".
//!
//! # Replay
//!
//! A restored database may be older than the record. [`replay`] applies each
//! restriction effect of the record, in record order, to the restored
//! database through the same ports the services use, and only ever
//! restricts:
//!
//! 1. the cause event is already in the restored ledger: **skipped**;
//! 2. a replay event of an earlier (interrupted) run exists (deterministic
//!    idempotency key `recovery-replay:<cause_event_id>`): **skipped**;
//! 3. the target is absent or the restriction already holds: **noop**,
//!    nothing is created;
//! 4. otherwise the same event type is appended as a NEW ledger event:
//!    **applied**.
//!
//! Replayed events are written through the UNDECORATED [`CommitPort`]: they
//! are consequences of effects the record already holds, so they must never
//! be recorded again. Their header actor is the system, except a member
//! removal, which keeps the person who removed the member when the record
//! names one; the original actor otherwise stays in the event's own field.
//! Their causation and correlation id is the
//! cause event's id.
//!
//! A `ScopeReduced` effect (reserved, no event produces it) cannot be applied
//! safely and fails the whole replay before anything is written.
//!
//! A `MaterialDeletionRequested` effect reads the material's stream: it is
//! **skipped** when the stream holds the request the effect names (the cause
//! itself, or an earlier replay's request caused by it), a **noop** when the
//! material is absent from the restored database or another request already
//! restricts it. For a request the restored ledger does not hold, the effect
//! alone proves nothing: the record writes it BEFORE the ledger commit, so a
//! conflict, a failed commit or a cancelled server function leaves an effect
//! for a request nobody accepted, and a restore erases the text irreversibly.
//!
//! # The proof of acceptance
//!
//! The record holds a second, content-free fact per deletion request: the
//! outcome of the ledger commit, written after it (`RequestAccepted`,
//! `RequestRejected`; see [`crate::recovery_commit`]). A deletion effect the
//! restored ledger does not hold is
//!
//! - **applied** (a new `MaterialDeletionRequested` for the person the record
//!   names, header actor: the system, causation: the cause) only when the
//!   record holds a `RequestAccepted` for the same cause event id. A
//!   `RequestRejected` never overrides it: acceptance is the stronger fact;
//! - a **noop** when the record holds only a `RequestRejected`;
//! - **unproven** when it holds neither. [`replay`] then fails with
//!   [`ReplayError::Unproven`] BEFORE any write, [`count_pending`] counts it
//!   and [`count_unproven`] reports it: the restore neither erases nor opens
//!   until `recovery-resolve` settles the request against the live ledger.
//!
//! The only evidence is the record: the absence of the event in a backup taken
//! before the request is not evidence of non-acceptance, and an event a replay
//! wrote is not evidence of the original commit (the proof names the original
//! request's id). The replay does not judge who may ask: the record only
//! states that the request was accepted, and the restriction it writes is the
//! one the request already made. Removing the stored text and bytes is not
//! the replay's business: that is [`crate::recovery_erasure::erase_restored`],
//! and [`confirm_deletions`] says where each effect stands in the restored
//! ledger.
//!
//! A `ConnectorScopeRevoked` effect reads the topic's scope stream (the cause
//! check and the receipt check are the same as above); it is a **noop** when
//! the named grant is not active in the restored state (absent or already
//! revoked), and otherwise appends a new `ConnectorScopeRevoked` for exactly
//! that grant with the effect's actor, without any content write. A grant is
//! never replayed: after a restore it is re-granted through
//! `cli admin connector-scope grant`.
//!
//! The material reason of a re-applied `MaterialWithdrawn` or
//! `MaterialAccessLost` is the fixed, content-free [`REPLAY_REASON`]: the
//! record deliberately never held the original reason.

use std::collections::{BTreeMap, BTreeSet};

use ideapot_domain::{
    access::{evolve_topic_access, TopicAccessFacts},
    connector::{
        connector_scope_stream_id, ConnectorScopeEvent, ConnectorScopeRevoked, ConnectorScopeState,
    },
    data_processing::{self, RevokeDataProcessingApproval},
    recovery::{
        verify_chain, verify_chain_not_older, ChainError, EffectKind, RecordHead, RecoveryEffect,
        Segment,
    },
    sharing::{self, ShareState, ShareStopped, SharingError, StopSharing},
    sharing_policy::{workspace_policy_stream_id, SharingAdminRevoked, SharingPolicyState},
    source::{
        self, MaterialState, MaterialWithdrawn, ReportMaterialAccessLost, RequestMaterialDeletion,
        SourceError,
    },
    topic::{decide_member, TopicMemberCommand},
};
use ideapot_kernel::{
    hashchain::{Actor, ActorKind, EventHeader},
    sha2::{Digest, Sha256},
    Uuid,
};

use crate::ports::{
    CommitBatch, CommitPort, ContentWrite, DataProcessingReadPort, ExpectedStreamVersion,
    IdempotencyKey, IdempotencyRecord, LedgerReaderPort, PortError, RecoveryRecordError,
    RecoveryRecordPort,
};
use crate::{ClockPort, ContentRef, DomainEvent, IdPort, RecordedDomainEvent};

/// The one system reason stored with every re-applied material restriction.
pub const REPLAY_REASON: &str = "Re-applied from the recovery record after a restore.";

/// Header actor id of replayed events.
pub const REPLAY_ACTOR_ID: &str = "recovery-replay";

const REPLAY_COMMAND_TYPE: &str = "RecoveryReplay";
const REPLAY_DIGEST_TAG: &[u8] = b"ideapot.recovery-replay.v1\0";

// ── Gate ─────────────────────────────────────────────────────────────────────

/// Why the recovery record does not open the gate. One variant per exit class.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum GateError {
    /// No record store is configured (exit 10).
    NotConfigured,
    /// The record is missing or not initialised (exit 11).
    Missing(String),
    /// Undecodable, bad digest or unknown codec version (exit 12).
    Corrupt(String),
    /// Sequence gap, previous-digest mismatch, installation change, or not
    /// starting at genesis (exit 13).
    Discontinuous(String),
    /// Older than, or forked from, the expected head (exit 14).
    Stale(String),
    /// The record store could not be reached (exit 15).
    Unavailable(String),
}

impl GateError {
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::NotConfigured => 10,
            Self::Missing(_) => 11,
            Self::Corrupt(_) => 12,
            Self::Discontinuous(_) => 13,
            Self::Stale(_) => 14,
            Self::Unavailable(_) => 15,
        }
    }

    pub const fn class(&self) -> &'static str {
        match self {
            Self::NotConfigured => "not-configured",
            Self::Missing(_) => "missing",
            Self::Corrupt(_) => "corrupt",
            Self::Discontinuous(_) => "discontinuous",
            Self::Stale(_) => "stale",
            Self::Unavailable(_) => "unavailable",
        }
    }

    pub fn detail(&self) -> &str {
        match self {
            Self::NotConfigured => "the recovery record store is not configured",
            Self::Missing(d)
            | Self::Corrupt(d)
            | Self::Discontinuous(d)
            | Self::Stale(d)
            | Self::Unavailable(d) => d,
        }
    }
}

impl core::fmt::Display for GateError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}: {}", self.class(), self.detail())
    }
}

impl std::error::Error for GateError {}

/// A record whose continuity from genesis up to `head` is proven.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerifiedRecord {
    pub head: RecordHead,
    pub segments: Vec<Segment>,
}

impl VerifiedRecord {
    /// Every effect, in record order.
    pub fn effects(&self) -> Vec<RecoveryEffect> {
        self.segments
            .iter()
            .flat_map(|segment| segment.effects.iter().cloned())
            .collect()
    }

    pub fn effect_count(&self) -> usize {
        self.segments.iter().map(|s| s.effects.len()).sum()
    }

    /// Where every deletion effect is held in the record: the segment that
    /// carries it, in record order.
    pub fn deletion_positions(&self) -> Vec<DeletionPosition> {
        self.segments
            .iter()
            .flat_map(|segment| {
                segment
                    .effects
                    .iter()
                    .filter(|effect| effect.kind == EffectKind::MaterialDeletionRequested)
                    .filter_map(|effect| {
                        Some(DeletionPosition {
                            cause_event_id: effect.cause_event_id,
                            material_id: effect.material_id?,
                            topic_id: effect.topic_id?,
                            sequence: segment.sequence,
                            segment_digest: segment.digest,
                        })
                    })
            })
            .collect()
    }

    /// The segment of the record that holds the first `RequestAccepted` of the
    /// request `cause_event_id` names: the evidence a restore of an older
    /// backup applies that request on (see the module docs). `None` when the
    /// record holds no acceptance of it, whatever other effects it holds.
    pub fn accepted_sequence(&self, cause_event_id: Uuid) -> Option<u64> {
        self.segments
            .iter()
            .find(|segment| {
                segment.effects.iter().any(|effect| {
                    effect.kind == EffectKind::RequestAccepted
                        && effect.cause_event_id == cause_event_id
                })
            })
            .map(|segment| segment.sequence)
    }

    /// The head of the newest segment that holds a deletion effect or the
    /// outcome of a deletion request, or `None` when the record holds neither.
    /// As `--expected-head` it admits only a record that reaches the effect
    /// and its acceptance (an expected head at the effect alone would admit a
    /// record that lost the outcome).
    pub fn deletion_head(&self) -> Option<RecordHead> {
        self.segments
            .iter()
            .rev()
            .find(|segment| {
                segment.effects.iter().any(|effect| {
                    effect.kind == EffectKind::MaterialDeletionRequested || effect.kind.is_outcome()
                })
            })
            .map(Segment::head)
    }
}

/// The segment of the record that holds one deletion effect. Ids and the
/// segment's chain position only.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeletionPosition {
    pub cause_event_id: Uuid,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    /// Sequence of the segment holding the effect.
    pub sequence: u64,
    /// Digest of that segment.
    pub segment_digest: [u8; 32],
}

impl DeletionPosition {
    /// The record head at the segment holding the effect.
    pub const fn head(&self) -> RecordHead {
        RecordHead {
            sequence: self.sequence,
            digest: self.segment_digest,
        }
    }
}

fn chain_error(error: ChainError) -> GateError {
    match error {
        ChainError::Empty => GateError::Missing("the record holds no segment".into()),
        ChainError::BadDigest { sequence } => {
            GateError::Corrupt(format!("segment {sequence} fails its digest"))
        }
        ChainError::UnknownVersion { sequence } => {
            GateError::Corrupt(format!("segment {sequence} has an unknown codec version"))
        }
        ChainError::NotGenesis => {
            GateError::Discontinuous("the record does not start at a genesis segment".into())
        }
        ChainError::InstallationChanged => {
            GateError::Discontinuous("the installation id changes inside the record".into())
        }
        ChainError::SequenceGap { expected, found } => GateError::Discontinuous(format!(
            "sequence gap: expected {expected}, found {found}"
        )),
        ChainError::PrevDigestMismatch { sequence } => GateError::Discontinuous(format!(
            "segment {sequence} does not chain to its predecessor"
        )),
        ChainError::Stale {
            expected_sequence,
            found_sequence,
        } => GateError::Stale(format!(
            "the record reaches sequence {found_sequence}, the expected head is at {expected_sequence} or forked"
        )),
    }
}

pub(crate) fn record_error(error: RecoveryRecordError) -> GateError {
    match error {
        RecoveryRecordError::Unavailable(d) => GateError::Unavailable(d),
        RecoveryRecordError::Corrupt(d) => GateError::Corrupt(d),
        RecoveryRecordError::Rejected(d) => GateError::Missing(d),
    }
}

/// Verifies `segments` as one chain from genesis; with `expected` also that the
/// chain contains that head (not stale, not forked).
pub fn verify_segments(
    segments: Vec<Segment>,
    expected: Option<&RecordHead>,
) -> Result<VerifiedRecord, GateError> {
    let head = match expected {
        Some(expected) => verify_chain_not_older(&segments, expected),
        None => verify_chain(&segments),
    }
    .map_err(chain_error)?;
    Ok(VerifiedRecord { head, segments })
}

/// Reads the whole record and proves it (see the module docs).
pub async fn gate(
    record: &dyn RecoveryRecordPort,
    expected: Option<&RecordHead>,
) -> Result<VerifiedRecord, GateError> {
    let segments = record.read_all().await.map_err(record_error)?;
    verify_segments(segments, expected)
}

// ── Export / import ──────────────────────────────────────────────────────────

/// Why an exported directory cannot be imported.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// The target record already exists (exit 18).
    NotEmpty,
    /// The input is not exactly one valid chain with genesis (exit 18).
    Invalid(String),
    /// The target store failed (its own exit class).
    Store(GateError),
}

impl ImportError {
    pub const fn exit_code(&self) -> i32 {
        match self {
            Self::NotEmpty | Self::Invalid(_) => 18,
            Self::Store(error) => error.exit_code(),
        }
    }

    pub const fn class(&self) -> &'static str {
        match self {
            Self::NotEmpty | Self::Invalid(_) => "import-rejected",
            Self::Store(error) => error.class(),
        }
    }

    pub fn detail(&self) -> String {
        match self {
            Self::NotEmpty => "the target record already exists".into(),
            Self::Invalid(d) => d.clone(),
            Self::Store(error) => error.detail().to_owned(),
        }
    }
}

/// File name of one exported segment: the 20-digit sequence and `.seg`.
pub fn segment_file_name(sequence: u64) -> String {
    format!("{sequence:020}.seg")
}

fn parse_segment_file_name(name: &str) -> Option<u64> {
    let digits = name.strip_suffix(".seg")?;
    if digits.len() != 20 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// A directory listing (file name, bytes) to a verified chain. Pure: the
/// caller reads the files. Every name must be a segment name, every file one
/// canonical segment of the sequence its name states, and together they must
/// be one chain from genesis.
pub fn chain_from_files(files: &[(String, Vec<u8>)]) -> Result<VerifiedRecord, ImportError> {
    let mut by_sequence = BTreeMap::new();
    for (name, bytes) in files {
        let sequence = parse_segment_file_name(name)
            .ok_or_else(|| ImportError::Invalid(format!("unexpected file name {name}")))?;
        let segment = Segment::decode(bytes)
            .map_err(|error| ImportError::Invalid(format!("{name} does not decode: {error:?}")))?;
        if segment.sequence != sequence {
            return Err(ImportError::Invalid(format!(
                "{name} holds sequence {}",
                segment.sequence
            )));
        }
        by_sequence.insert(sequence, segment);
    }
    verify_segments(by_sequence.into_values().collect(), None)
        .map_err(|error| ImportError::Invalid(error.to_string()))
}

/// Writes a verified chain into an EMPTY record through the port. The chain is
/// rebuilt with `init` and `append`; segment encoding is deterministic, so the
/// result must carry the source's head, which is checked. A target that
/// already exists is refused before anything is written. An import that
/// fails midway leaves a partial record that must be cleared by the operator.
pub async fn import_chain(
    record: &dyn RecoveryRecordPort,
    chain: &VerifiedRecord,
) -> Result<RecordHead, ImportError> {
    let genesis = chain
        .segments
        .first()
        .ok_or_else(|| ImportError::Invalid("the chain holds no segment".into()))?;
    let store = |error| ImportError::Store(record_error(error));
    let mut head = match record.init(genesis.installation_id).await {
        Ok(head) => head,
        Err(RecoveryRecordError::Rejected(_)) => return Err(ImportError::NotEmpty),
        Err(error) => return Err(store(error)),
    };
    for segment in chain.segments.iter().skip(1) {
        head = record.append(&segment.effects).await.map_err(store)?;
    }
    if head != chain.head {
        return Err(ImportError::Invalid(
            "the imported record does not reproduce the source head".into(),
        ));
    }
    Ok(head)
}

// ── Replay ───────────────────────────────────────────────────────────────────

/// Counts of one replay run.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ReplayReport {
    pub applied: usize,
    pub skipped: usize,
    pub noop: usize,
}

/// Why a replay did not complete (exit 17).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ReplayError {
    /// A kind that cannot be applied safely (reserved).
    Unsupported(EffectKind),
    /// This many deletion requests of the record are not in the restored
    /// ledger and the record neither confirms nor refuses them: nothing was
    /// written and nothing was erased.
    Unproven(usize),
    /// The restored database could not be read or written.
    Database(PortError),
    /// The data contradicts what the record's effect says (a decision that
    /// must hold did not).
    Inconsistent(String),
}

impl ReplayError {
    pub const fn exit_code(&self) -> i32 {
        17
    }

    pub const fn class(&self) -> &'static str {
        "replay-failed"
    }

    pub fn detail(&self) -> String {
        match self {
            Self::Unsupported(kind) => format!("effect kind {kind:?} cannot be replayed"),
            Self::Unproven(count) => format!(
                "{count} deletion request(s) of the record have no confirmed outcome: not applied, nothing erased"
            ),
            Self::Database(error) => format!("restored database: {error}"),
            Self::Inconsistent(d) => d.clone(),
        }
    }
}

impl core::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{}: {}", self.class(), self.detail())
    }
}

impl std::error::Error for ReplayError {}

impl From<PortError> for ReplayError {
    fn from(error: PortError) -> Self {
        Self::Database(error)
    }
}

/// The ports a replay reads and writes. `commit` MUST be the undecorated
/// commit port, never a `RecordingCommitPort`.
#[derive(Clone, Copy)]
pub struct ReplayPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub ledger: &'a dyn LedgerReaderPort,
    pub approvals: &'a dyn DataProcessingReadPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

enum Target {
    /// An existing stream at its current version.
    Stream { stream_id: Uuid, version: u64 },
    /// A stream the event opens (approval withdrawals each use a new one).
    NewStream,
}

struct Planned {
    target: Target,
    event: DomainEvent,
    /// The event's reason content must be written with the batch.
    writes_reason: bool,
}

enum Decision {
    Skipped,
    Noop,
    /// A deletion request the ledger lacks and the record neither confirms nor
    /// refuses.
    Unproven,
    Apply(Box<Planned>),
}

fn need<T>(value: Option<T>, what: &str) -> Result<T, ReplayError> {
    value.ok_or_else(|| ReplayError::Inconsistent(format!("effect lacks {what}")))
}

fn has_cause(events: &[RecordedDomainEvent], cause: Uuid) -> bool {
    events.iter().any(|e| e.header.event_id == cause)
}

/// Where a deletion effect stands in the restored ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Reflected {
    /// The request event the effect names is in the ledger (the backup was
    /// taken after it).
    Original,
    /// A request caused by the effect was written by a replay.
    Replayed,
    /// The material already carries a request of another cause.
    ByOtherRequest,
    /// The material is not in the restored database: nothing to restrict.
    TargetAbsent,
    /// The material exists, no request restricts it and the record proves the
    /// request was accepted: the replay applies it.
    Missing,
    /// The material exists, no request restricts it and the record holds only
    /// a refusal of the request (`RequestRejected`): it was never accepted, so
    /// there is nothing to apply and nothing to remove.
    Unaccepted,
    /// The material exists, no request restricts it and the record holds
    /// neither an acceptance nor a refusal: the outcome is unknown.
    Unproven,
}

impl Reflected {
    /// Whether the restored ledger holds the effect's restriction or has
    /// nothing it could apply to. `Missing` and `Unproven` are not durable;
    /// `Unaccepted` is (the request never happened).
    pub const fn is_durable(self) -> bool {
        !matches!(self, Self::Missing | Self::Unproven)
    }
}

/// The outcomes of deletion requests the record holds, by cause event id.
struct Proofs {
    accepted: BTreeSet<Uuid>,
    rejected: BTreeSet<Uuid>,
}

impl Proofs {
    fn of(effects: &[RecoveryEffect]) -> Self {
        let mut proofs = Self {
            accepted: BTreeSet::new(),
            rejected: BTreeSet::new(),
        };
        for effect in effects {
            match effect.kind {
                EffectKind::RequestAccepted => {
                    proofs.accepted.insert(effect.cause_event_id);
                }
                EffectKind::RequestRejected => {
                    proofs.rejected.insert(effect.cause_event_id);
                }
                _ => {}
            }
        }
        proofs
    }
}

/// One deletion effect read against the restored ledger.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeletionConfirmation {
    pub cause_event_id: Uuid,
    pub material_id: Uuid,
    pub topic_id: Uuid,
    /// The request event that restricts the material, when one does.
    pub request_event_id: Option<Uuid>,
    /// The material stream's version right after that request event.
    pub stream_version: Option<u64>,
    pub reflected: Reflected,
}

/// The first deletion request of one material's stream.
struct SeenRequest {
    event_id: Uuid,
    causation_id: Uuid,
    stream_version: u64,
}

struct MaterialLedger {
    state: MaterialState,
    request: Option<SeenRequest>,
}

impl MaterialLedger {
    fn fold(events: &[RecordedDomainEvent]) -> Self {
        let mut state = MaterialState::default();
        let mut request = None;
        for (index, recorded) in events.iter().enumerate() {
            source::evolve(&mut state, &recorded.event);
            if request.is_none()
                && matches!(recorded.event, DomainEvent::MaterialDeletionRequested(_))
            {
                request = Some(SeenRequest {
                    event_id: recorded.header.event_id,
                    causation_id: recorded.header.causation_id,
                    stream_version: index as u64 + 1,
                });
            }
        }
        Self { state, request }
    }

    /// Where the effect of `cause` stands. Only a request the ledger lacks
    /// consults the record's outcomes: an acceptance (it wins over a refusal)
    /// is `Missing`, a refusal alone `Unaccepted`, neither `Unproven`. A
    /// ledger event never proves acceptance except as `Original`, the request
    /// event of that very cause.
    fn reflected(&self, cause: Uuid, topic_id: Uuid, proofs: &Proofs) -> Reflected {
        if !self
            .state
            .material
            .as_ref()
            .is_some_and(|material| material.topic_id == topic_id)
        {
            return Reflected::TargetAbsent;
        }
        match &self.request {
            Some(request) if request.event_id == cause => Reflected::Original,
            Some(request) if request.causation_id == cause => Reflected::Replayed,
            Some(_) => Reflected::ByOtherRequest,
            None if proofs.accepted.contains(&cause) => Reflected::Missing,
            None if proofs.rejected.contains(&cause) => Reflected::Unaccepted,
            None => Reflected::Unproven,
        }
    }
}

fn needs_reason(kind: EffectKind) -> bool {
    matches!(
        kind,
        EffectKind::MaterialWithdrawn | EffectKind::MaterialAccessLost
    )
}

fn idempotency_key(cause_event_id: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: Uuid::nil(),
        command_type: REPLAY_COMMAND_TYPE.to_owned(),
        scope_marker: format!("recovery-replay:{cause_event_id}"),
        key: cause_event_id,
    }
}

fn request_digest(kind: EffectKind, cause_event_id: Uuid) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(REPLAY_DIGEST_TAG);
    hasher.update([kind.tag()]);
    hasher.update(cause_event_id.as_bytes());
    hasher.finalize().into()
}

/// The receipt a replay stored for the deletion request it wrote for `cause`:
/// the replay event's own idempotency record (result bytes and cursor tokens),
/// read by the same key and digest the replay committed it under. `None` when
/// no replay of that cause committed.
pub(crate) async fn deletion_replay_receipt(
    commit: &dyn CommitPort,
    cause_event_id: Uuid,
) -> Result<Option<crate::ports::CommitReceipt>, PortError> {
    commit
        .lookup_idempotent(
            &idempotency_key(cause_event_id),
            request_digest(EffectKind::MaterialDeletionRequested, cause_event_id),
        )
        .await
}

/// Header actor of a replayed event: the system, except a member removal that
/// the record attributes to a person (the original remover stays visible).
fn header_actor(effect: &RecoveryEffect) -> Actor {
    match (effect.kind, effect.actor_id) {
        (EffectKind::TopicMemberRemoved, Some(person)) => Actor {
            kind: ActorKind::Human,
            id: person.to_string(),
        },
        _ => Actor {
            kind: ActorKind::System,
            id: REPLAY_ACTOR_ID.to_owned(),
        },
    }
}

/// Whether `actor` is the system actor every replayed event is attributed to
/// (a replayed member removal that keeps its remover is not).
pub(crate) fn is_replay_actor(actor: &Actor) -> bool {
    actor.kind == ActorKind::System && actor.id == REPLAY_ACTOR_ID
}

/// `ShareStopped` built directly. Reached only when the record names a
/// stopping actor who is not the share's sharer, which the share's own rules
/// forbid and a real ledger never holds. The record only ever narrows access,
/// so the stop is still applied with the actor the record states.
fn forced_share_stopped(share_id: Uuid, topic_id: Uuid, stopped_by: Uuid) -> ShareStopped {
    ShareStopped {
        schema_version: 1,
        share_id,
        topic_id,
        stopped_by,
    }
}

/// `MaterialWithdrawn` built directly, for the same reason as
/// [`forced_share_stopped`]: the withdrawing actor is not the registrant.
fn forced_material_withdrawn(
    material_id: Uuid,
    topic_id: Uuid,
    withdrawn_by: Uuid,
    reason: ContentRef,
) -> MaterialWithdrawn {
    MaterialWithdrawn {
        schema_version: 1,
        material_id,
        topic_id,
        withdrawn_by,
        reason,
    }
}

impl ReplayPorts<'_> {
    async fn already_replayed(&self, effect: &RecoveryEffect) -> Result<bool, ReplayError> {
        Ok(self
            .commit
            .lookup_idempotent(
                &idempotency_key(effect.cause_event_id),
                request_digest(effect.kind, effect.cause_event_id),
            )
            .await?
            .is_some())
    }

    async fn plan(
        &self,
        effect: &RecoveryEffect,
        reason: &ContentRef,
        proofs: &Proofs,
    ) -> Result<Decision, ReplayError> {
        let cause = effect.cause_event_id;
        match effect.kind {
            EffectKind::ScopeReduced => Err(ReplayError::Unsupported(effect.kind)),
            // An outcome restricts nothing: it only settles a deletion effect.
            EffectKind::RequestAccepted | EffectKind::RequestRejected => Ok(Decision::Skipped),
            EffectKind::MaterialDeletionRequested => {
                let material_id = need(effect.material_id, "a material")?;
                let topic_id = need(effect.topic_id, "a topic")?;
                let actor = need(effect.actor_id, "an actor")?;
                let events = self.ledger.load_events(material_id).await?;
                let ledger = MaterialLedger::fold(&events);
                match ledger.reflected(cause, topic_id, proofs) {
                    Reflected::Original | Reflected::Replayed => return Ok(Decision::Skipped),
                    _ if self.already_replayed(effect).await? => return Ok(Decision::Skipped),
                    Reflected::TargetAbsent | Reflected::ByOtherRequest | Reflected::Unaccepted => {
                        return Ok(Decision::Noop)
                    }
                    Reflected::Unproven => return Ok(Decision::Unproven),
                    Reflected::Missing => {}
                }
                let event = source::decide_request_deletion(
                    &ledger.state,
                    RequestMaterialDeletion {
                        material_id,
                        topic_id,
                        requested_by: actor,
                    },
                )
                .map_err(|error| ReplayError::Inconsistent(error.to_string()))?;
                Ok(Decision::Apply(Box::new(Planned {
                    target: Target::Stream {
                        stream_id: material_id,
                        version: events.len() as u64,
                    },
                    event: DomainEvent::MaterialDeletionRequested(event),
                    writes_reason: false,
                })))
            }
            EffectKind::ShareStopped => {
                let share_id = need(effect.share_id, "a share")?;
                let topic_id = need(effect.topic_id, "a topic")?;
                let actor = need(effect.actor_id, "an actor")?;
                let events = self.ledger.load_events(share_id).await?;
                if has_cause(&events, cause) || self.already_replayed(effect).await? {
                    return Ok(Decision::Skipped);
                }
                let mut state = ShareState::default();
                for recorded in &events {
                    sharing::evolve(&mut state, &recorded.event);
                }
                if state.stopped
                    || !state
                        .share
                        .as_ref()
                        .is_some_and(|share| share.topic_id == topic_id)
                {
                    return Ok(Decision::Noop);
                }
                let event = match sharing::decide_stop(
                    &state,
                    StopSharing {
                        share_id,
                        topic_id,
                        stopped_by: actor,
                    },
                ) {
                    Ok(event) => event,
                    Err(SharingError::NotSharer) => forced_share_stopped(share_id, topic_id, actor),
                    Err(other) => return Err(ReplayError::Inconsistent(other.to_string())),
                };
                Ok(Decision::Apply(Box::new(Planned {
                    target: Target::Stream {
                        stream_id: share_id,
                        version: events.len() as u64,
                    },
                    event: DomainEvent::ShareStopped(event),
                    writes_reason: false,
                })))
            }
            EffectKind::TopicMemberRemoved => {
                let topic_id = need(effect.topic_id, "a topic")?;
                let member_id = need(effect.member_id, "a member")?;
                let events = self.ledger.load_events(topic_id).await?;
                if has_cause(&events, cause) || self.already_replayed(effect).await? {
                    return Ok(Decision::Skipped);
                }
                let mut facts = TopicAccessFacts {
                    topic_id,
                    members: Default::default(),
                    related: Default::default(),
                    version: 0,
                };
                for (index, recorded) in events.iter().enumerate() {
                    evolve_topic_access(&mut facts, &recorded.event, index as u64 + 1);
                }
                if !facts.members.contains(&member_id) {
                    return Ok(Decision::Noop);
                }
                let event = decide_member(
                    &facts,
                    TopicMemberCommand::Remove {
                        topic_id,
                        member_id,
                    },
                )
                .map_err(|error| ReplayError::Inconsistent(format!("{error:?}")))?;
                Ok(Decision::Apply(Box::new(Planned {
                    target: Target::Stream {
                        stream_id: topic_id,
                        version: events.len() as u64,
                    },
                    event,
                    writes_reason: false,
                })))
            }
            EffectKind::MaterialWithdrawn | EffectKind::MaterialAccessLost => {
                let material_id = need(effect.material_id, "a material")?;
                let topic_id = need(effect.topic_id, "a topic")?;
                let actor = need(effect.actor_id, "an actor")?;
                let events = self.ledger.load_events(material_id).await?;
                if has_cause(&events, cause) || self.already_replayed(effect).await? {
                    return Ok(Decision::Skipped);
                }
                let mut state = MaterialState::default();
                for recorded in &events {
                    source::evolve(&mut state, &recorded.event);
                }
                if !state
                    .material
                    .as_ref()
                    .is_some_and(|material| material.topic_id == topic_id)
                {
                    return Ok(Decision::Noop);
                }
                let event = if effect.kind == EffectKind::MaterialWithdrawn {
                    if state.withdrawn {
                        return Ok(Decision::Noop);
                    }
                    let command = source::WithdrawMaterial {
                        material_id,
                        topic_id,
                        withdrawn_by: actor,
                        reason: reason.clone(),
                    };
                    DomainEvent::MaterialWithdrawn(
                        match source::decide_withdraw_material(&state, command) {
                            Ok(event) => event,
                            Err(SourceError::WithdrawalDenied) => forced_material_withdrawn(
                                material_id,
                                topic_id,
                                actor,
                                reason.clone(),
                            ),
                            Err(other) => return Err(ReplayError::Inconsistent(other.to_string())),
                        },
                    )
                } else {
                    if state.access_lost_by.contains(&actor) {
                        return Ok(Decision::Noop);
                    }
                    DomainEvent::MaterialAccessLost(
                        source::decide_report_access_lost(
                            &state,
                            ReportMaterialAccessLost {
                                material_id,
                                topic_id,
                                reported_by: actor,
                                reason: reason.clone(),
                            },
                        )
                        .map_err(|error| ReplayError::Inconsistent(error.to_string()))?,
                    )
                };
                Ok(Decision::Apply(Box::new(Planned {
                    target: Target::Stream {
                        stream_id: material_id,
                        version: events.len() as u64,
                    },
                    event,
                    writes_reason: true,
                })))
            }
            EffectKind::SharingAdminRevoked => {
                let account = need(effect.account_id, "an account")?;
                let actor = need(effect.actor_id, "an actor")?;
                let stream_id = workspace_policy_stream_id();
                let events = self.ledger.load_events(stream_id).await?;
                if has_cause(&events, cause) || self.already_replayed(effect).await? {
                    return Ok(Decision::Skipped);
                }
                let mut state = SharingPolicyState::default();
                for recorded in &events {
                    state.apply(&recorded.event);
                }
                if !state.admins.contains(&account) {
                    return Ok(Decision::Noop);
                }
                // The policy has no decide function for a revocation; the
                // only precondition (the account is an administrator) was
                // just checked.
                Ok(Decision::Apply(Box::new(Planned {
                    target: Target::Stream {
                        stream_id,
                        version: events.len() as u64,
                    },
                    event: DomainEvent::SharingAdminRevoked(SharingAdminRevoked {
                        account,
                        revoked_by: actor,
                    }),
                    writes_reason: false,
                })))
            }
            // A replaced approval is withdrawn like a revoked one: the replay
            // never re-creates an approval (that would grant), it revokes the
            // key's active approval when the cause is not in the ledger.
            EffectKind::DataProcessingApprovalRevoked
            | EffectKind::DataProcessingApprovalReplaced => {
                let topic_id = need(effect.topic_id, "a topic")?;
                let actor = need(effect.actor_id, "an actor")?;
                let provider = need(effect.provider.clone(), "a provider")?;
                let purpose = need(effect.purpose.clone(), "a purpose")?;
                let history = self
                    .approvals
                    .data_processing_history(topic_id, &provider, &purpose)
                    .await?;
                if has_cause(&history, cause) || self.already_replayed(effect).await? {
                    return Ok(Decision::Skipped);
                }
                let keys = self.approvals.data_processing_keys(topic_id).await?;
                let in_force = keys
                    .keys
                    .iter()
                    .find(|state| {
                        state.approval.provider == provider && state.approval.purpose == purpose
                    })
                    .is_some_and(|state| state.current().is_some());
                if !in_force {
                    return Ok(Decision::Noop);
                }
                let event = data_processing::decide_revoke(RevokeDataProcessingApproval {
                    topic_id,
                    provider,
                    purpose,
                    revoked_by: actor,
                })
                .map_err(|error| ReplayError::Inconsistent(error.to_string()))?;
                Ok(Decision::Apply(Box::new(Planned {
                    target: Target::NewStream,
                    event: DomainEvent::DataProcessingApprovalRevoked(event),
                    writes_reason: false,
                })))
            }
            // A revoked connector scope is withdrawn again. The replay reads
            // the topic's scope stream, appends a new revocation only for a
            // grant that is still active and never grants anything: a later,
            // distinct grant is another grant id and stays untouched.
            EffectKind::ConnectorScopeRevoked => {
                let topic_id = need(effect.topic_id, "a topic")?;
                let grant_id = need(effect.grant_id, "a grant")?;
                let actor = need(effect.actor_id, "an actor")?;
                let stream_id = connector_scope_stream_id(topic_id);
                let events = self.ledger.load_events(stream_id).await?;
                if has_cause(&events, cause) || self.already_replayed(effect).await? {
                    return Ok(Decision::Skipped);
                }
                let mut state = ConnectorScopeState::new(topic_id);
                for recorded in &events {
                    state.apply_domain(&recorded.event).map_err(|error| {
                        ReplayError::Inconsistent(format!(
                            "the connector scope stream contradicts itself: {error:?}"
                        ))
                    })?;
                }
                if state.grant(grant_id).is_none() {
                    return Ok(Decision::Noop);
                }
                Ok(Decision::Apply(Box::new(Planned {
                    target: Target::Stream {
                        stream_id,
                        version: events.len() as u64,
                    },
                    event: DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
                        ConnectorScopeRevoked {
                            topic_id,
                            grant_id,
                            revoked_by: actor,
                        },
                    )),
                    writes_reason: false,
                })))
            }
        }
    }

    async fn apply(
        &self,
        effect: &RecoveryEffect,
        planned: Planned,
        reason: ContentRef,
    ) -> Result<(), ReplayError> {
        let (stream_id, version) = match planned.target {
            Target::Stream { stream_id, version } => (stream_id, version),
            Target::NewStream => (self.ids.next_uuid(), 0),
        };
        let recorded = RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: self.ids.next_event_id(),
                causation_id: effect.cause_event_id,
                correlation_id: effect.cause_event_id,
                actor: header_actor(effect),
                recorded_at: self.clock.now_micros(),
                stream_id,
                payload: crate::canonicalize(&planned.event),
            },
            event: planned.event,
        };
        self.commit
            .commit(CommitBatch {
                expected_versions: vec![ExpectedStreamVersion { stream_id, version }],
                topic_guard: None,
                events: vec![recorded],
                content_writes: if planned.writes_reason {
                    vec![ContentWrite {
                        reference: reason,
                        body: REPLAY_REASON.to_owned(),
                    }]
                } else {
                    Vec::new()
                },
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: idempotency_key(effect.cause_event_id),
                    request_digest: request_digest(effect.kind, effect.cause_event_id),
                    result_bytes: Vec::new(),
                },
            })
            .await?;
        Ok(())
    }
}

fn reject_reserved(effects: &[RecoveryEffect]) -> Result<(), ReplayError> {
    match effects.iter().find(|e| e.kind == EffectKind::ScopeReduced) {
        Some(effect) => Err(ReplayError::Unsupported(effect.kind)),
        None => Ok(()),
    }
}

/// Reads every deletion effect of `effects` against the restored ledger, in
/// order, `Missing`, `Unaccepted` and `Unproven` included (the outcomes among
/// `effects` classify a request the ledger lacks). Read only: nothing is
/// written.
pub async fn confirm_deletions(
    ports: ReplayPorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<Vec<DeletionConfirmation>, ReplayError> {
    let proofs = Proofs::of(effects);
    let mut confirmations = Vec::new();
    for effect in effects
        .iter()
        .filter(|e| e.kind == EffectKind::MaterialDeletionRequested)
    {
        let material_id = need(effect.material_id, "a material")?;
        let topic_id = need(effect.topic_id, "a topic")?;
        let events = ports.ledger.load_events(material_id).await?;
        let ledger = MaterialLedger::fold(&events);
        let reflected = ledger.reflected(effect.cause_event_id, topic_id, &proofs);
        let request = ledger.request.as_ref().filter(|_| {
            !matches!(
                reflected,
                Reflected::TargetAbsent
                    | Reflected::Missing
                    | Reflected::Unaccepted
                    | Reflected::Unproven
            )
        });
        confirmations.push(DeletionConfirmation {
            cause_event_id: effect.cause_event_id,
            material_id,
            topic_id,
            request_event_id: request.map(|request| request.event_id),
            stream_version: request.map(|request| request.stream_version),
            reflected,
        });
    }
    Ok(confirmations)
}

/// The distinct deletion requests of `effects` that the restored ledger does
/// not hold and that the record neither confirms (`RequestAccepted`) nor
/// refuses (`RequestRejected`).
async fn unproven_causes(
    ports: ReplayPorts<'_>,
    effects: &[RecoveryEffect],
    proofs: &Proofs,
) -> Result<BTreeSet<Uuid>, ReplayError> {
    let unwritten = ContentRef {
        content_id: Uuid::nil(),
        version: 1,
    };
    let mut causes = BTreeSet::new();
    for effect in effects
        .iter()
        .filter(|e| e.kind == EffectKind::MaterialDeletionRequested)
    {
        if matches!(
            ports.plan(effect, &unwritten, proofs).await?,
            Decision::Unproven
        ) {
            causes.insert(effect.cause_event_id);
        }
    }
    Ok(causes)
}

/// Deletion requests of `effects` the restored ledger does not hold and the
/// record neither confirms nor refuses, once per request. Read only: nothing
/// is written. [`replay`] fails with [`ReplayError::Unproven`] while it is not 0.
pub async fn count_unproven(
    ports: ReplayPorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<usize, ReplayError> {
    let proofs = Proofs::of(effects);
    Ok(unproven_causes(ports, effects, &proofs).await?.len())
}

/// Applies `effects` in order (see the module docs). Resumable and idempotent:
/// running it again applies nothing that is already in force. Every effect is
/// checked first, without writing: a deletion request the record neither
/// confirms nor refuses fails the whole replay with [`ReplayError::Unproven`]
/// before anything is written.
pub async fn replay(
    ports: ReplayPorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<ReplayReport, ReplayError> {
    reject_reserved(effects)?;
    let proofs = Proofs::of(effects);
    let unproven = unproven_causes(ports, effects, &proofs).await?.len();
    if unproven > 0 {
        return Err(ReplayError::Unproven(unproven));
    }
    let mut report = ReplayReport::default();
    for effect in effects.iter().filter(|e| !e.kind.is_outcome()) {
        let reason = ContentRef {
            content_id: if needs_reason(effect.kind) {
                ports.ids.next_uuid()
            } else {
                Uuid::nil()
            },
            version: 1,
        };
        match ports.plan(effect, &reason, &proofs).await? {
            Decision::Skipped => report.skipped += 1,
            Decision::Noop => report.noop += 1,
            // The state changed under the replay since the check above.
            Decision::Unproven => return Err(ReplayError::Unproven(1)),
            Decision::Apply(planned) => {
                ports.apply(effect, *planned, reason).await?;
                report.applied += 1;
            }
        }
    }
    Ok(report)
}

/// Effects that [`replay`] would still apply to the database right now, plus
/// the deletion requests that are unproven (a restore cannot open while one
/// exists). Read only: nothing is written.
pub async fn count_pending(
    ports: ReplayPorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<usize, ReplayError> {
    reject_reserved(effects)?;
    let proofs = Proofs::of(effects);
    let unwritten = ContentRef {
        content_id: Uuid::nil(),
        version: 1,
    };
    let mut pending = 0;
    for effect in effects.iter().filter(|e| !e.kind.is_outcome()) {
        if matches!(
            ports.plan(effect, &unwritten, &proofs).await?,
            Decision::Apply(_) | Decision::Unproven
        ) {
            pending += 1;
        }
    }
    Ok(pending)
}
