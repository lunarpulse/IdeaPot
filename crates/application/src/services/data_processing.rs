// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Keyed model data-processing approvals (AD-11, DF-3).
//!
//! An approval belongs to one `(topic, provider, purpose)` key: a new approval
//! of a key replaces that key's settings as a whole, a withdrawal stops every
//! transmission for it, and other keys are never touched. Two kinds of caller
//! exist:
//!
//! - the trusted operator paths (`approve_data_processing`,
//!   `revoke_data_processing`): the CLI and seed resolve the approver
//!   themselves and replace unconditionally;
//! - the web paths (`read_`, `preview_`, `set_`, `revoke_..._approval`): the
//!   actor comes from the authenticated principal, must be a persisted shared
//!   administrator and a member of the topic, and every write carries the key
//!   version the preview showed.

use super::ai_session::{hash, map_commit, principal_id, record, AiSessionCommandError};
use super::model_admission::acquire_dispatch_gate;
use super::sharing_policy::{load_policy, SharingPolicyError};
use crate::{
    sharing_policy::workspace_policy_stream_id, AccessReadPort, ActorKind, ApprovalKeyState,
    ApproveDataProcessing, ClockPort, CommitBatch, CommitPort, DataProcessingApprovalRevoked,
    DataProcessingApprovalSet, DataProcessingKeys, DataProcessingReadPort, DomainEvent,
    ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord, LedgerPosition,
    LedgerReaderPort, PortError, Principal, RecordedDomainEvent, RevokeDataProcessingApproval,
    SetDataProcessingApproval, TopicAccessSnapshot, TopicSnapshotGuard, Uuid,
};
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use ideapot_wire::MessageCodeWire;
use serde::Serialize;

/// Provider every model call of this deployment goes to.
pub const MODEL_PROVIDER: &str = "openai";
/// Purpose every model call of this deployment is approved for.
pub const MODEL_PURPOSE: &str = "demo";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataProcessingCommandError {
    Unauthenticated,
    /// The topic does not exist for the actor, or the actor is not a shared
    /// administrator: the two are never told apart.
    NotFound,
    Denied,
    /// The key changed since the version the request names.
    Conflict,
    Storage,
    /// A definite refusal of the request, as the closed code the screen words.
    Invalid(MessageCodeWire),
}

impl core::fmt::Display for DataProcessingCommandError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Unauthenticated => f.write_str("unauthenticated"),
            Self::NotFound => f.write_str("not found"),
            Self::Denied => f.write_str("request denied"),
            Self::Conflict => f.write_str("command conflicts with prior state"),
            Self::Storage => f.write_str("storage unavailable"),
            Self::Invalid(code) => f.write_str(&ideapot_wire::refusal_token(*code)),
        }
    }
}
impl std::error::Error for DataProcessingCommandError {}

impl From<PortError> for DataProcessingCommandError {
    fn from(error: PortError) -> Self {
        match error {
            PortError::Conflict => Self::Conflict,
            PortError::NotFound => Self::NotFound,
            PortError::Denied => Self::Denied,
            PortError::Unavailable(_) => Self::Storage,
        }
    }
}

impl From<SharingPolicyError> for DataProcessingCommandError {
    fn from(error: SharingPolicyError) -> Self {
        match error {
            SharingPolicyError::Unauthenticated => Self::Unauthenticated,
            SharingPolicyError::NotFound => Self::NotFound,
            SharingPolicyError::Denied => Self::Denied,
            SharingPolicyError::Conflict => Self::Conflict,
            SharingPolicyError::Storage => Self::Storage,
            SharingPolicyError::Invalid(reason) => Self::Invalid(reason),
        }
    }
}

/// Operator command: approve the listed topics for one provider setting, one
/// keyed approval per topic, replacing each key unconditionally. No actor
/// check: the trusted CLI and seed own that boundary.
pub async fn approve_data_processing(
    commit: &dyn CommitPort,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    principal: &Principal,
    command: ApproveDataProcessing,
    command_id: Uuid,
) -> Result<(), AiSessionCommandError> {
    let owner = principal_id(principal)?;
    let request = serde_json::to_vec(&command).map_err(|_| AiSessionCommandError::Storage)?;
    let digest = hash(&request);
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "ApproveDataProcessing".into(),
        scope_marker: "provider-approval".into(),
        key: command_id,
    };
    if commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
        .is_some()
    {
        return Ok(());
    }
    // An approval may replace one in force: ordered against model dispatches
    // of its key until it is committed.
    let _dispatch_gate = acquire_dispatch_gate(commit, &command.provider, &command.purpose)
        .await
        .map_err(map_commit)?;
    let mut expected_versions = Vec::new();
    let mut events = Vec::new();
    for approval in ideapot_domain::data_processing::decide(command) {
        let stream_id = ids.next_uuid();
        expected_versions.push(ExpectedStreamVersion {
            stream_id,
            version: 0,
        });
        events.push(record(
            DomainEvent::DataProcessingApprovalSet(approval),
            principal,
            stream_id,
            ids,
            clock,
            key.key,
        ));
    }
    commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions,
            events,
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: Vec::new(),
            },
        })
        .await
        .map_err(map_commit)?;
    Ok(())
}

/// Operator command: withdraw the approval of one key unconditionally.
/// Returns whether a withdrawal was recorded; a key with nothing in force
/// records nothing (running it again is harmless).
pub async fn revoke_data_processing(
    commit: &dyn CommitPort,
    reader: &dyn DataProcessingReadPort,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    principal: &Principal,
    command: RevokeDataProcessingApproval,
    command_id: Uuid,
) -> Result<bool, AiSessionCommandError> {
    let owner = principal_id(principal)?;
    let request = serde_json::to_vec(&command).map_err(|_| AiSessionCommandError::Storage)?;
    let digest = hash(&request);
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "RevokeDataProcessing".into(),
        scope_marker: "provider-approval".into(),
        key: command_id,
    };
    if let Some(receipt) = commit
        .lookup_idempotent(&key, digest)
        .await
        .map_err(map_commit)?
    {
        return Ok(receipt.result_bytes == [1]);
    }
    let event = ideapot_domain::data_processing::decide_revoke(command)
        .map_err(|error| AiSessionCommandError::Invalid(approval_code(&error)))?;
    // Ordered against model dispatches of the key until the withdrawal is
    // committed (or found unnecessary).
    let _dispatch_gate = acquire_dispatch_gate(commit, &event.provider, &event.purpose)
        .await
        .map_err(map_commit)?;
    let keys = reader
        .data_processing_keys(event.topic_id)
        .await
        .map_err(map_commit)?;
    let in_force = key_state(&keys, &event.provider, &event.purpose)
        .is_some_and(|state| state.current().is_some());
    let stream_id = ids.next_uuid();
    let (expected_versions, events) = if in_force {
        (
            vec![ExpectedStreamVersion {
                stream_id,
                version: 0,
            }],
            vec![record(
                DomainEvent::DataProcessingApprovalRevoked(event.clone()),
                principal,
                stream_id,
                ids,
                clock,
                key.key,
            )],
        )
    } else {
        (Vec::new(), Vec::new())
    };
    commit
        .commit(CommitBatch {
            // The key must not change between the read and the withdrawal.
            topic_guard: in_force.then(|| {
                TopicSnapshotGuard::approval_only(
                    event.topic_id,
                    &event.provider,
                    &event.purpose,
                    keys.position,
                )
            }),
            expected_versions,
            events,
            content_writes: vec![],
            attachment_writes: vec![],
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: vec![u8::from(in_force)],
            },
        })
        .await
        .map_err(map_commit)?;
    Ok(in_force)
}

/// Dependencies of the web approval paths.
#[derive(Clone, Copy)]
pub struct DataProcessingCommandPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub ledger: &'a dyn LedgerReaderPort,
    pub access: &'a dyn AccessReadPort,
    pub reader: &'a dyn DataProcessingReadPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// What a topic member sees of the topic's approvals.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataProcessingView {
    /// Ordered by `(provider, purpose)`; a withdrawn key stays listed.
    pub keys: Vec<ApprovalKeyState>,
    /// The ledger head of the read snapshot.
    pub position: LedgerPosition,
    /// Whether the viewer may change approvals: a shared administrator. A
    /// display hint; every write decides again on the server.
    pub can_edit: bool,
}

/// One requested change of a key, as the preview and the commit judge it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DataProcessingChange {
    Set(SetDataProcessingApproval),
    Revoke(RevokeDataProcessingApproval),
}

impl DataProcessingChange {
    fn topic_id(&self) -> Uuid {
        match self {
            Self::Set(command) => command.topic_id,
            Self::Revoke(command) => command.topic_id,
        }
    }

    fn key(&self) -> (&str, &str) {
        match self {
            Self::Set(command) => (command.provider.as_str(), command.purpose.as_str()),
            Self::Revoke(command) => (command.provider.as_str(), command.purpose.as_str()),
        }
    }
}

/// The server-issued preview of one change. Nothing is recorded.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataProcessingPreview {
    /// The key's current version (`0` for a key never approved); the commit
    /// carries it as `expected_version`.
    pub version: u64,
    /// The approval in force now, if any.
    pub before: Option<DataProcessingApprovalSet>,
    /// The approval in force after the change; `None` for a withdrawal.
    pub after: Option<DataProcessingApprovalSet>,
}

/// Approvals of a topic for any member; a non-member is told nothing.
pub async fn read_data_processing(
    ports: DataProcessingCommandPorts<'_>,
    principal: &Principal,
    topic_id: Uuid,
) -> Result<DataProcessingView, DataProcessingCommandError> {
    let actor = human_id(principal)?;
    member_snapshot(ports.access, actor, topic_id).await?;
    let (workspace, _) = load_policy(ports.ledger, workspace_policy_stream_id()).await?;
    let keys = ports.reader.data_processing_keys(topic_id).await?;
    // Membership and the administrator set must still hold after the read.
    member_snapshot(ports.access, actor, topic_id).await?;
    Ok(DataProcessingView {
        keys: keys.keys,
        position: keys.position,
        can_edit: workspace.admins.contains(&actor),
    })
}

/// Shows what `change` would replace and produce, with the key version the
/// commit must carry. Requires the same authority as the commit.
pub async fn preview_data_processing(
    ports: DataProcessingCommandPorts<'_>,
    principal: &Principal,
    change: DataProcessingChange,
) -> Result<DataProcessingPreview, DataProcessingCommandError> {
    let actor = human_id(principal)?;
    authorize_admin(ports, actor, change.topic_id()).await?;
    let after = judge(&change, actor)?;
    let keys = ports.reader.data_processing_keys(change.topic_id()).await?;
    let (provider, purpose) = change.key();
    let state = key_state(&keys, provider, purpose);
    let before = state.and_then(|state| state.current()).cloned();
    if after.is_none() && before.is_none() {
        return Err(DataProcessingCommandError::Invalid(
            MessageCodeWire::NoApprovalToWithdraw,
        ));
    }
    Ok(DataProcessingPreview {
        version: state.map_or(0, |state| state.version),
        before,
        after,
    })
}

/// Approves or replaces one key. `expected_version` is the version the preview
/// reported; a key that moved on since is a `Conflict` and nothing is recorded.
pub async fn set_data_processing_approval(
    ports: DataProcessingCommandPorts<'_>,
    principal: &Principal,
    command: SetDataProcessingApproval,
    expected_version: u64,
    command_id: Uuid,
) -> Result<(), DataProcessingCommandError> {
    let actor = human_id(principal)?;
    commit_change(
        ports,
        principal,
        actor,
        "SetDataProcessingApproval",
        DataProcessingChange::Set(command),
        expected_version,
        command_id,
    )
    .await
}

/// Withdraws one key; otherwise as [`set_data_processing_approval`].
pub async fn revoke_data_processing_approval(
    ports: DataProcessingCommandPorts<'_>,
    principal: &Principal,
    command: RevokeDataProcessingApproval,
    expected_version: u64,
    command_id: Uuid,
) -> Result<(), DataProcessingCommandError> {
    let actor = human_id(principal)?;
    commit_change(
        ports,
        principal,
        actor,
        "RevokeDataProcessingApproval",
        DataProcessingChange::Revoke(command),
        expected_version,
        command_id,
    )
    .await
}

async fn commit_change(
    ports: DataProcessingCommandPorts<'_>,
    principal: &Principal,
    actor: Uuid,
    command_type: &str,
    change: DataProcessingChange,
    expected_version: u64,
    command_id: Uuid,
) -> Result<(), DataProcessingCommandError> {
    let key = IdempotencyKey {
        principal_id: actor,
        command_type: command_type.into(),
        scope_marker: "deployment-data-processing".into(),
        key: command_id,
    };
    let digest = request_digest(&(&change_wire(&change), expected_version))?;
    let _guard = ports.commit.acquire_command_guard(&key).await?;
    // A receipt is the first result, including after the actor lost the right.
    if ports
        .commit
        .lookup_idempotent(&key, digest)
        .await?
        .is_some()
    {
        return Ok(());
    }
    let authority = authorize_admin(ports, actor, change.topic_id()).await?;
    // A withdrawal or replacement is ordered against model dispatches of its
    // key until it is committed.
    let (provider, purpose) = change.key();
    let _dispatch_gate = acquire_dispatch_gate(ports.commit, provider, purpose).await?;
    let event = match (judge(&change, actor)?, &change) {
        (Some(approval), _) => DomainEvent::DataProcessingApprovalSet(approval),
        (None, DataProcessingChange::Revoke(command)) => {
            DomainEvent::DataProcessingApprovalRevoked(DataProcessingApprovalRevoked {
                topic_id: command.topic_id,
                provider: command.provider.clone(),
                purpose: command.purpose.clone(),
                revoked_by: command.revoked_by,
            })
        }
        (None, DataProcessingChange::Set(_)) => return Err(DataProcessingCommandError::Storage),
    };
    let keys = ports.reader.data_processing_keys(change.topic_id()).await?;
    let (provider, purpose) = change.key();
    let state = key_state(&keys, provider, purpose);
    if state.map_or(0, |state| state.version) != expected_version {
        return Err(DataProcessingCommandError::Conflict);
    }
    if matches!(change, DataProcessingChange::Revoke(_))
        && state.is_none_or(|state| state.current().is_none())
    {
        return Err(DataProcessingCommandError::Invalid(
            MessageCodeWire::NoApprovalToWithdraw,
        ));
    }
    let stream_id = ports.ids.next_uuid();
    ports
        .commit
        .commit(CommitBatch {
            expected_versions: vec![
                // The administrator set read above must not change.
                ExpectedStreamVersion {
                    stream_id: workspace_policy_stream_id(),
                    version: authority.workspace_version,
                },
                ExpectedStreamVersion {
                    stream_id,
                    version: 0,
                },
            ],
            // Membership must hold and the key must not have moved.
            topic_guard: Some(
                TopicSnapshotGuard::for_topic(
                    change.topic_id(),
                    authority.snapshot.authorization_position,
                )
                .with_approval(provider, purpose, keys.position),
            ),
            events: vec![record_event(ports, principal, stream_id, command_id, event)],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: Vec::new(),
            },
        })
        .await?;
    Ok(())
}

/// Validates `change` for `actor` and returns the approval in force after it,
/// `None` for a withdrawal. The recorded approver or reviser is always the
/// actor: a request naming anyone else is refused.
fn judge(
    change: &DataProcessingChange,
    actor: Uuid,
) -> Result<Option<DataProcessingApprovalSet>, DataProcessingCommandError> {
    match change {
        DataProcessingChange::Set(command) => {
            if command.approver_id != actor {
                return Err(DataProcessingCommandError::Invalid(
                    MessageCodeWire::AccountMismatch,
                ));
            }
            command
                .criteria
                .validate_complete()
                .map_err(|error| DataProcessingCommandError::Invalid(approval_code(&error)))?;
            ideapot_domain::data_processing::decide_set(command.clone())
                .map(Some)
                .map_err(|error| DataProcessingCommandError::Invalid(approval_code(&error)))
        }
        DataProcessingChange::Revoke(command) => {
            if command.revoked_by != actor {
                return Err(DataProcessingCommandError::Invalid(
                    MessageCodeWire::AccountMismatch,
                ));
            }
            ideapot_domain::data_processing::decide_revoke(command.clone())
                .map_err(|error| DataProcessingCommandError::Invalid(approval_code(&error)))?;
            Ok(None)
        }
    }
}

/// The refusal of an approval whose `part` is empty or whose criterion is
/// not recorded.
fn approval_code(error: &ideapot_domain::data_processing::DataProcessingError) -> MessageCodeWire {
    use ideapot_domain::data_processing::DataProcessingError as E;
    use ideapot_wire::DataApprovalPartWire as P;
    let part = |name: &str| match name {
        "provider" => Some(P::Provider),
        "model_id" => Some(P::ModelId),
        "purpose" => Some(P::Purpose),
        "training_use_excluded" => Some(P::TrainingUseExcluded),
        "abuse_log_retention_accepted" => Some(P::AbuseLogRetentionAccepted),
        "abuse_log_note" => Some(P::AbuseLogNote),
        "subprocessors_reviewed_on" => Some(P::SubprocessorsReviewedOn),
        _ => None,
    };
    match error {
        E::Empty(name) => part(name).map(|part| MessageCodeWire::DataApprovalEmpty { part }),
        E::Criteria(name) => part(name).map(|part| MessageCodeWire::DataApprovalCriterion { part }),
    }
    .unwrap_or(MessageCodeWire::InvalidRequest)
}

fn key_state<'a>(
    keys: &'a DataProcessingKeys,
    provider: &str,
    purpose: &str,
) -> Option<&'a ApprovalKeyState> {
    keys.keys
        .iter()
        .find(|state| state.approval.provider == provider && state.approval.purpose == purpose)
}

struct Authority {
    snapshot: TopicAccessSnapshot,
    workspace_version: u64,
}

/// Member of the topic and persisted shared administrator. Both failures are
/// the same `NotFound`: a topic owner is not an administrator by that fact.
async fn authorize_admin(
    ports: DataProcessingCommandPorts<'_>,
    actor: Uuid,
    topic_id: Uuid,
) -> Result<Authority, DataProcessingCommandError> {
    let snapshot = member_snapshot(ports.access, actor, topic_id).await?;
    let (workspace, workspace_version) =
        load_policy(ports.ledger, workspace_policy_stream_id()).await?;
    if !workspace.admins.contains(&actor) {
        return Err(DataProcessingCommandError::NotFound);
    }
    Ok(Authority {
        snapshot,
        workspace_version,
    })
}

async fn member_snapshot(
    access: &dyn AccessReadPort,
    actor: Uuid,
    topic_id: Uuid,
) -> Result<TopicAccessSnapshot, DataProcessingCommandError> {
    let snapshot = access
        .topic_access_snapshot(topic_id)
        .await?
        .ok_or(DataProcessingCommandError::NotFound)?;
    if !super::access::AccessService::<dyn AccessReadPort>::topic_decision(actor, &snapshot).allowed
    {
        return Err(DataProcessingCommandError::NotFound);
    }
    Ok(snapshot)
}

fn human_id(principal: &Principal) -> Result<Uuid, DataProcessingCommandError> {
    if principal.actor.kind != ActorKind::Human {
        return Err(DataProcessingCommandError::Denied);
    }
    principal
        .actor
        .id
        .parse()
        .map_err(|_| DataProcessingCommandError::Unauthenticated)
}

#[derive(Serialize)]
enum ChangeWire<'a> {
    Set(&'a SetDataProcessingApproval),
    Revoke(&'a RevokeDataProcessingApproval),
}

fn change_wire(change: &DataProcessingChange) -> ChangeWire<'_> {
    match change {
        DataProcessingChange::Set(command) => ChangeWire::Set(command),
        DataProcessingChange::Revoke(command) => ChangeWire::Revoke(command),
    }
}

fn request_digest(request: &impl Serialize) -> Result<[u8; 32], DataProcessingCommandError> {
    let bytes = serde_json::to_vec(request).map_err(|_| DataProcessingCommandError::Storage)?;
    Ok(Sha256::digest(&bytes).into())
}

fn record_event(
    ports: DataProcessingCommandPorts<'_>,
    principal: &Principal,
    stream_id: Uuid,
    command_id: Uuid,
    event: DomainEvent,
) -> RecordedDomainEvent {
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ports.ids.next_event_id(),
            causation_id: command_id,
            correlation_id: command_id,
            actor: principal.actor.clone(),
            recorded_at: ports.clock.now_micros(),
            stream_id,
            payload: crate::canonicalize(&event),
        },
        event,
    }
}
