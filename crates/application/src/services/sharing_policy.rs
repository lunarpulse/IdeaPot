// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ledger-backed sharing defaults. Defaults select new form values, never access rights.

use crate::{
    sharing_policy::{topic_policy_stream_id, workspace_policy_stream_id, SharingPolicyState},
    AccessReadPort, ActorKind, ClockPort, CommitBatch, CommitPort, DomainEvent, EventHeader,
    ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord, LedgerReaderPort, PortError,
    Principal, RecordedDomainEvent, SharingAdminDesignated, SharingAdminRevoked, SharingAudience,
    SharingDefaultSet, SharingScope, TopicAccessSnapshot, TopicSnapshotGuard, Uuid,
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{MessageCodeWire, SharingPolicyWire};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharingPolicyError {
    Unauthenticated,
    NotFound,
    Denied,
    Conflict,
    Storage,
    /// A definite refusal of the request, as the closed code the screen words.
    Invalid(MessageCodeWire),
}

impl core::fmt::Display for SharingPolicyError {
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
impl std::error::Error for SharingPolicyError {}

impl From<PortError> for SharingPolicyError {
    fn from(error: PortError) -> Self {
        match error {
            PortError::Conflict => Self::Conflict,
            PortError::NotFound => Self::NotFound,
            PortError::Denied => Self::Denied,
            PortError::Unavailable(_) => Self::Storage,
        }
    }
}

/// Dependencies for one atomic policy command. No independently mutable policy cache exists.
#[derive(Clone, Copy)]
pub struct SharingPolicyCommandPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub ledger: &'a dyn LedgerReaderPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// CLI-only trust boundary. The caller resolves `account` to an existing Human account.
/// This deliberately does not require an existing administrator: the trusted CLI bootstraps
/// and repairs designation, whereas web policy writes always require a persisted grant.
pub async fn designate_sharing_admin(
    ports: SharingPolicyCommandPorts<'_>,
    principal: &Principal,
    account: Uuid,
    designated: bool,
    command_id: Uuid,
) -> Result<(), SharingPolicyError> {
    let actor = human_id(principal)?;
    if account.is_nil() {
        return Err(SharingPolicyError::Invalid(MessageCodeWire::PersonRequired));
    }
    let key = command_key(actor, "DesignateSharingAdmin", command_id);
    let digest = request_digest(&(account, designated))?;
    let _guard = ports.commit.acquire_command_guard(&key).await?;
    if ports
        .commit
        .lookup_idempotent(&key, digest)
        .await?
        .is_some()
    {
        return Ok(());
    }
    let stream_id = workspace_policy_stream_id();
    let (state, version) = load_policy(ports.ledger, stream_id).await?;
    let event = if state.admins.contains(&account) == designated {
        None
    } else if designated {
        Some(DomainEvent::SharingAdminDesignated(
            SharingAdminDesignated {
                account,
                designated_by: actor,
            },
        ))
    } else {
        Some(DomainEvent::SharingAdminRevoked(SharingAdminRevoked {
            account,
            revoked_by: actor,
        }))
    };
    ports
        .commit
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion { stream_id, version }],
            topic_guard: None,
            events: event
                .into_iter()
                .map(|event| record(ports, principal, stream_id, command_id, event))
                .collect(),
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

/// Persists only policy. Registration handlers continue to validate and persist concrete
/// audience choices, and private AI sessions remain independent of this policy.
pub async fn set_sharing_default(
    ports: SharingPolicyCommandPorts<'_>,
    access: &dyn AccessReadPort,
    principal: &Principal,
    scope: SharingScope,
    audience: SharingAudience,
    command_id: Uuid,
    context_topic: Option<Uuid>,
) -> Result<(), SharingPolicyError> {
    let actor = human_id(principal)?;
    let key = command_key(actor, "SetSharingDefault", command_id);
    let digest = request_digest(&(&scope, &audience, context_topic))?;
    let _guard = ports.commit.acquire_command_guard(&key).await?;
    // A receipt is the first result, including after an administrator is revoked.
    if ports
        .commit
        .lookup_idempotent(&key, digest)
        .await?
        .is_some()
    {
        return Ok(());
    }
    let workspace_id = workspace_policy_stream_id();
    let (workspace, workspace_version) = load_policy(ports.ledger, workspace_id).await?;
    if !workspace.admins.contains(&actor) {
        return Err(SharingPolicyError::Denied);
    }
    // Web settings have a topic context even for a deployment-wide write. This
    // check belongs after receipt lookup so lost successful responses replay.
    let topic_id = match (scope, context_topic) {
        (SharingScope::Topic { topic_id }, Some(context)) if topic_id != context => {
            return Err(SharingPolicyError::Invalid(MessageCodeWire::InvalidRequest));
        }
        (SharingScope::Topic { topic_id }, _) => Some(topic_id),
        (SharingScope::Workspace, context) => context,
    };
    let topic_guard = if let Some(topic_id) = topic_id {
        let snapshot = member_snapshot(access, actor, topic_id).await?;
        Some(TopicSnapshotGuard::for_topic(
            topic_id,
            snapshot.authorization_position,
        ))
    } else {
        None
    };
    let mut expected_versions = vec![ExpectedStreamVersion {
        stream_id: workspace_id,
        version: workspace_version,
    }];
    let stream_id = match scope {
        SharingScope::Workspace => workspace_id,
        SharingScope::Topic { topic_id } => {
            let stream_id = topic_policy_stream_id(topic_id);
            let (_, version) = load_policy(ports.ledger, stream_id).await?;
            expected_versions.push(ExpectedStreamVersion { stream_id, version });
            stream_id
        }
    };
    let event = DomainEvent::SharingDefaultSet(SharingDefaultSet {
        scope,
        audience,
        set_by: actor,
    });
    ports
        .commit
        .commit(CommitBatch {
            expected_versions,
            topic_guard,
            events: vec![record(ports, principal, stream_id, command_id, event)],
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

/// A topic member sees only applicable defaults and their own capability, never the roster.
pub async fn read_sharing_policy(
    ledger: &dyn LedgerReaderPort,
    access: &dyn AccessReadPort,
    principal: &Principal,
    topic_id: Uuid,
) -> Result<SharingPolicyWire, SharingPolicyError> {
    let actor = human_id(principal)?;
    // Stream versions only increase. A stable workspace head across the topic
    // read proves both policy values coexisted, without attributing either stream
    // to the topic or introducing a separate mutable projection.
    for _ in 0..3 {
        member_snapshot(access, actor, topic_id).await?;
        let (workspace, version) = load_policy(ledger, workspace_policy_stream_id()).await?;
        let (topic, _) = load_policy(ledger, topic_policy_stream_id(topic_id)).await?;
        if !ledger
            .load_events_from(workspace_policy_stream_id(), version)
            .await?
            .is_empty()
        {
            continue;
        }
        member_snapshot(access, actor, topic_id).await?;
        return Ok(policy_wire(&workspace, Some(&topic), actor));
    }
    member_snapshot(access, actor, topic_id).await?;
    Err(SharingPolicyError::Conflict)
}

/// Deployment-level CLI inspection, with no topic content or administrator roster.
pub async fn read_workspace_sharing_default(
    ledger: &dyn LedgerReaderPort,
    principal: &Principal,
) -> Result<SharingPolicyWire, SharingPolicyError> {
    let actor = human_id(principal)?;
    let (workspace, _) = load_policy(ledger, workspace_policy_stream_id()).await?;
    if !workspace.admins.contains(&actor) {
        return Err(SharingPolicyError::Denied);
    }
    Ok(policy_wire(&workspace, None, actor))
}

pub(super) async fn load_policy(
    ledger: &dyn LedgerReaderPort,
    stream_id: Uuid,
) -> Result<(SharingPolicyState, u64), SharingPolicyError> {
    let events = ledger.load_events(stream_id).await?;
    let version = u64::try_from(events.len()).map_err(|_| SharingPolicyError::Storage)?;
    let mut state = SharingPolicyState::default();
    for recorded in &events {
        state.apply(&recorded.event);
    }
    Ok((state, version))
}

fn policy_wire(
    workspace: &SharingPolicyState,
    topic: Option<&SharingPolicyState>,
    actor: Uuid,
) -> SharingPolicyWire {
    let workspace_default = workspace.default.as_ref().map(audience_label);
    let topic_default = topic
        .and_then(|state| state.default.as_ref())
        .map(audience_label);
    let source = if topic_default.is_some() {
        Some("Topic default".into())
    } else if workspace_default.is_some() {
        Some("Workspace default".into())
    } else {
        None
    };
    SharingPolicyWire {
        effective_default: topic_default.clone().or_else(|| workspace_default.clone()),
        workspace_default,
        topic_default,
        source,
        can_edit: workspace.admins.contains(&actor),
    }
}

fn audience_label(audience: &SharingAudience) -> String {
    match audience {
        SharingAudience::OnlyMe => "Only me",
        SharingAudience::TopicMembers => "Topic members",
    }
    .into()
}

async fn member_snapshot(
    access: &dyn AccessReadPort,
    actor: Uuid,
    topic_id: Uuid,
) -> Result<TopicAccessSnapshot, SharingPolicyError> {
    let snapshot = access
        .topic_access_snapshot(topic_id)
        .await?
        .ok_or(SharingPolicyError::NotFound)?;
    if !super::access::AccessService::<dyn AccessReadPort>::topic_decision(actor, &snapshot).allowed
    {
        return Err(SharingPolicyError::NotFound);
    }
    Ok(snapshot)
}

fn human_id(principal: &Principal) -> Result<Uuid, SharingPolicyError> {
    if principal.actor.kind != ActorKind::Human {
        return Err(SharingPolicyError::Denied);
    }
    principal
        .actor
        .id
        .parse()
        .map_err(|_| SharingPolicyError::Unauthenticated)
}

fn command_key(actor: Uuid, command_type: &str, command_id: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: actor,
        command_type: command_type.into(),
        scope_marker: "deployment-sharing-policy".into(),
        key: command_id,
    }
}

fn request_digest(request: &impl Serialize) -> Result<[u8; 32], SharingPolicyError> {
    let bytes = serde_json::to_vec(request).map_err(|_| SharingPolicyError::Storage)?;
    Ok(Sha256::digest(&bytes).into())
}

fn record(
    ports: SharingPolicyCommandPorts<'_>,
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
