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
//! A `MaterialDeletionRequested` effect is applied by no replay: its
//! restriction is a fact of the ledger, not something a replay can write
//! without a person's request. It counts as in force (skipped) only when the
//! database holds the request event the effect names. Otherwise, and for any
//! effect an older backup or an orphaned intent leaves behind, the whole
//! replay (and the pending count) fails before anything is written: a
//! restore that cannot prove the restriction is not opened as if it held.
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

use std::collections::BTreeMap;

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
    source::{self, MaterialState, MaterialWithdrawn, ReportMaterialAccessLost, SourceError},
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

fn record_error(error: RecoveryRecordError) -> GateError {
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
    /// A kind that cannot be applied safely (reserved, or a restriction a
    /// replay cannot prove).
    Unsupported(EffectKind),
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
    Apply(Box<Planned>),
}

fn need<T>(value: Option<T>, what: &str) -> Result<T, ReplayError> {
    value.ok_or_else(|| ReplayError::Inconsistent(format!("effect lacks {what}")))
}

fn has_cause(events: &[RecordedDomainEvent], cause: Uuid) -> bool {
    events.iter().any(|e| e.header.event_id == cause)
}

fn needs_reason(kind: EffectKind) -> bool {
    matches!(
        kind,
        EffectKind::MaterialWithdrawn | EffectKind::MaterialAccessLost
    )
}

fn idempotency_key(effect: &RecoveryEffect) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: Uuid::nil(),
        command_type: REPLAY_COMMAND_TYPE.to_owned(),
        scope_marker: format!("recovery-replay:{}", effect.cause_event_id),
        key: effect.cause_event_id,
    }
}

fn request_digest(effect: &RecoveryEffect) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(REPLAY_DIGEST_TAG);
    hasher.update([effect.kind.tag()]);
    hasher.update(effect.cause_event_id.as_bytes());
    hasher.finalize().into()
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
            .lookup_idempotent(&idempotency_key(effect), request_digest(effect))
            .await?
            .is_some())
    }

    async fn plan(
        &self,
        effect: &RecoveryEffect,
        reason: &ContentRef,
    ) -> Result<Decision, ReplayError> {
        let cause = effect.cause_event_id;
        match effect.kind {
            EffectKind::ScopeReduced => Err(ReplayError::Unsupported(effect.kind)),
            EffectKind::MaterialDeletionRequested => {
                let material_id = need(effect.material_id, "a material")?;
                let topic_id = need(effect.topic_id, "a topic")?;
                let events = self.ledger.load_events(material_id).await?;
                let proven = events.iter().any(|recorded| {
                    recorded.header.event_id == cause
                        && matches!(
                            &recorded.event,
                            DomainEvent::MaterialDeletionRequested(event)
                                if event.material_id == material_id && event.topic_id == topic_id
                        )
                });
                if proven {
                    Ok(Decision::Skipped)
                } else {
                    Err(ReplayError::Unsupported(effect.kind))
                }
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
                    key: idempotency_key(effect),
                    request_digest: request_digest(effect),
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

/// Every deletion request in the record must be provable before any other
/// effect is written, so a mixed record never half applies.
async fn prove_deletions(
    ports: &ReplayPorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<(), ReplayError> {
    let unwritten = ContentRef {
        content_id: Uuid::nil(),
        version: 1,
    };
    for effect in effects
        .iter()
        .filter(|e| e.kind == EffectKind::MaterialDeletionRequested)
    {
        ports.plan(effect, &unwritten).await?;
    }
    Ok(())
}

/// Applies `effects` in order (see the module docs). Resumable and idempotent:
/// running it again applies nothing that is already in force.
pub async fn replay(
    ports: ReplayPorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<ReplayReport, ReplayError> {
    reject_reserved(effects)?;
    prove_deletions(&ports, effects).await?;
    let mut report = ReplayReport::default();
    for effect in effects {
        let reason = ContentRef {
            content_id: if needs_reason(effect.kind) {
                ports.ids.next_uuid()
            } else {
                Uuid::nil()
            },
            version: 1,
        };
        match ports.plan(effect, &reason).await? {
            Decision::Skipped => report.skipped += 1,
            Decision::Noop => report.noop += 1,
            Decision::Apply(planned) => {
                ports.apply(effect, *planned, reason).await?;
                report.applied += 1;
            }
        }
    }
    Ok(report)
}

/// Effects that [`replay`] would still apply to the database right now.
/// Read only: nothing is written.
pub async fn count_pending(
    ports: ReplayPorts<'_>,
    effects: &[RecoveryEffect],
) -> Result<usize, ReplayError> {
    reject_reserved(effects)?;
    prove_deletions(&ports, effects).await?;
    let unwritten = ContentRef {
        content_id: Uuid::nil(),
        version: 1,
    };
    let mut pending = 0;
    for effect in effects {
        if matches!(ports.plan(effect, &unwritten).await?, Decision::Apply(_)) {
            pending += 1;
        }
    }
    Ok(pending)
}
