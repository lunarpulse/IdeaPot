// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Refresh from source and adoption of the newer version found there.
//!
//! A refresh fetches the document once, through the same policy, scope,
//! admission and credential path as an import again, and compares the
//! normalized text's SHA-256 with the version the topic uses. What it finds
//! is recorded as an observation (`MaterialUpstreamChanged`), never as a
//! revision: nothing the topic derived from the current version moves until
//! the registrant adopts the observed text. A denial or a missing document
//! (after the credential rotation retry) is the registrant's own access loss,
//! and a later successful fetch closes that loss and no one else's. Every
//! other failure answers and writes nothing.
//!
//! Observations and restorations commit on the topic, scope and material
//! streams with no topic guard (a member removed or a grant revoked while the
//! fetch ran is a `Conflict`); a loss and an adoption go through the
//! workbench's reaction path like any material change.
use super::digest::{adopt_digest, refresh_digest};
use super::SERVICE;
use super::{attempt, material_unavailable, not_allowed, refused, scopes, Attempt, ConnectorPorts};
use crate::connectors_config::{admit, normalize_address};
use crate::services::observe;
use crate::services::topic_command::{member_snapshot, person, topic_command_key};
use crate::services::workbench::{
    allowed_materials, commit_workbench_batch, content, domain_error, Fold, WorkbenchBatch,
    WorkbenchError,
};
use crate::{
    AccessReadPort, AccessService, CommitBatch, CommitReceipt, ConnectorIssue, ConnectorKind,
    ConnectorSource, ContentDigest, ContentWrite, DomainEvent, ExpectedStreamVersion,
    IdempotencyKey, IdempotencyRecord, MaterialAudience, Principal, RecordedDomainEvent, Uuid,
    WorkbenchSnapshot,
};
use ideapot_domain::connector::connector_scope_stream_id;
use ideapot_domain::source::{
    self, MaterialAccessRestored, MaterialState, MaterialUpstreamChanged,
};
use ideapot_kernel::hashchain::EventHeader;
use ideapot_wire::connector::{
    AdoptOnlineVersionRequestWire, AdoptOnlineVersionWire, RefreshOnlineMaterialRequestWire,
    RefreshOnlineMaterialWire, RefreshOnlineOutcomeWire, GIT_ADOPT_UNAVAILABLE,
    GIT_REFRESH_UNAVAILABLE, ONLINE_ACCESS_LOST_REASON, ONLINE_ADOPT_NOT_HUMAN,
    ONLINE_ADOPT_NOT_REGISTRANT, ONLINE_ADOPT_NO_NEWER, ONLINE_ADOPT_REASON, ONLINE_ADOPT_SHARED,
    ONLINE_ADOPT_STALE, ONLINE_ADOPT_UNAVAILABLE, ONLINE_IMPORT_SCOPE_REVOKED,
    ONLINE_REFRESH_NOT_HUMAN, ONLINE_REFRESH_NOT_REGISTRANT, ONLINE_REFRESH_NO_SOURCE,
    ONLINE_REFRESH_UNCONFIRMED,
};
use std::collections::BTreeMap;

const REFRESH: &str = "RefreshOnlineMaterial";
const ADOPT: &str = "AdoptOnlineMaterialVersion";

fn invalid(sentence: &str) -> WorkbenchError {
    WorkbenchError::Invalid(sentence.into())
}

/// A Git document is neither refreshed nor adopted yet: refused before any
/// scope, admission, credential or source work, so nothing is fetched or
/// written.
fn is_git(registration: &source::MaterialRegistered) -> bool {
    registration
        .connector
        .as_ref()
        .is_some_and(|source| source.kind == ConnectorKind::Git)
}

fn answer(
    outcome: RefreshOnlineOutcomeWire,
    newer: bool,
    version: u64,
) -> RefreshOnlineMaterialWire {
    RefreshOnlineMaterialWire {
        outcome,
        newer,
        version,
        reason: None,
        cursor: None,
    }
}

fn refresh_receipt(
    result: &[u8],
    cursors: Vec<String>,
) -> Result<RefreshOnlineMaterialWire, WorkbenchError> {
    let mut answer: RefreshOnlineMaterialWire =
        serde_json::from_slice(result).map_err(|_| WorkbenchError::Unavailable)?;
    answer.cursor = Some(
        cursors
            .into_iter()
            .last()
            .ok_or(WorkbenchError::Unavailable)?,
    );
    Ok(answer)
}

fn adopt_receipt(
    result: &[u8],
    cursors: Vec<String>,
) -> Result<AdoptOnlineVersionWire, WorkbenchError> {
    let mut answer: AdoptOnlineVersionWire =
        serde_json::from_slice(result).map_err(|_| WorkbenchError::Unavailable)?;
    answer.cursor = cursors
        .into_iter()
        .last()
        .ok_or(WorkbenchError::Unavailable)?;
    Ok(answer)
}

/// The material's own events folded for the domain's decisions.
fn material_state(snapshot: &WorkbenchSnapshot, material_id: Uuid) -> MaterialState {
    let mut state = MaterialState::default();
    for recorded in snapshot
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == material_id)
    {
        source::evolve(&mut state, &recorded.event);
    }
    state
}

/// What a commit through the workbench's reaction path needs besides the
/// event itself.
struct Judged<'a> {
    ports: ConnectorPorts<'a>,
    principal: &'a Principal,
    principal_id: Uuid,
    snapshot: &'a WorkbenchSnapshot,
    fold: &'a Fold,
    key: IdempotencyKey,
    digest: [u8; 32],
    scope_version: u64,
    material_id: Uuid,
}

/// Commits one material event with the declared streams, premise graph and
/// atomic reactions every material change has (the same path as a pasted
/// revision and an import again).
async fn commit_through_workbench(
    judged: Judged<'_>,
    event: DomainEvent,
    writes: Vec<ContentWrite>,
    result_bytes: Vec<u8>,
) -> Result<CommitReceipt, WorkbenchError> {
    let Judged {
        ports,
        principal,
        principal_id,
        snapshot,
        fold,
        key,
        digest,
        scope_version,
        material_id,
    } = judged;
    let topic_id = snapshot.access.facts.topic_id;
    let mut topic_state = ideapot_domain::topic::TopicWorkbenchState::default();
    for recorded in snapshot
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == topic_id)
    {
        ideapot_domain::topic::evolve_workbench(&mut topic_state, &recorded.event);
    }
    let premise_graph = crate::services::premise::premise_graph(snapshot);
    let premise_claims = premise_graph.target_claims();
    let audience = fold
        .materials
        .get(&material_id)
        .ok_or(WorkbenchError::NotFound)?
        .registration
        .audience;
    let expected = BTreeMap::from([
        (topic_id, snapshot.access.facts.version),
        (connector_scope_stream_id(topic_id), scope_version),
        (
            material_id,
            fold.versions.get(&material_id).copied().unwrap_or_default(),
        ),
    ]);
    Box::pin(commit_workbench_batch(WorkbenchBatch {
        commit: ports.commit,
        ids: ports.ids,
        clock: ports.clock,
        principal,
        principal_id,
        snapshot,
        fold,
        key,
        digest,
        expected,
        writes,
        attachment_writes: Vec::new(),
        additional_events: Vec::new(),
        topic_state,
        source_event_id: ports.ids.next_event_id(),
        corrected_claim: None,
        objection_command: false,
        premise_graph: Some(premise_graph),
        premise_claims,
        premise_source: Some(crate::services::premise::PremiseSource::Material {
            material_id,
            audience,
        }),
        target_id: material_id,
        event,
        result_bytes: Some(result_bytes),
    }))
    .await
}

/// Refreshes an online material from its source. See the module comment for
/// what each outcome records.
pub async fn refresh_online_material(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: RefreshOnlineMaterialRequestWire,
) -> Result<RefreshOnlineMaterialWire, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        REFRESH,
        topic_id,
        refresh_inner(ports, principal, request),
    )
    .await
}

/// A result with no events describes the state the fetch started from; it is
/// only true if the topic, scope and material streams are still where that
/// state was read (the heads the commit would have expected), else the caller
/// would be told about a state it can no longer see.
async fn unmoved(
    ports: &ConnectorPorts<'_>,
    snapshot: &WorkbenchSnapshot,
    material_id: Uuid,
    scope_version: u64,
) -> Result<(), WorkbenchError> {
    let topic_id = snapshot.access.facts.topic_id;
    let now = ports
        .reads
        .workbench_snapshot(topic_id)
        .await?
        .ok_or(WorkbenchError::Conflict)?;
    let material_head = |snapshot: &WorkbenchSnapshot| {
        snapshot
            .events
            .iter()
            .filter(|recorded| recorded.header.stream_id == material_id)
            .count() as u64
    };
    if now.access.facts.version != snapshot.access.facts.version
        || material_head(&now) != material_head(snapshot)
    {
        return Err(WorkbenchError::Conflict);
    }
    if scopes(ports, topic_id).await?.version != scope_version {
        return Err(WorkbenchError::Conflict);
    }
    Ok(())
}

/// Order: person, raw validation, idempotency key and digest, command guard
/// and one member snapshot (`not found` for a non-member), idempotent replay
/// (after that authorization, with no fetch), the material's own refusals,
/// the scope, the stored address, the connection and policy check, admission,
/// the fetch and one atomic commit.
async fn refresh_inner(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: RefreshOnlineMaterialRequestWire,
) -> Result<(RefreshOnlineMaterialWire, bool), WorkbenchError> {
    let principal_id = person(principal, ONLINE_REFRESH_NOT_HUMAN)?;
    if request.expected_version == 0 {
        return Err(material_unavailable());
    }
    let topic_id = request.topic_id;
    let material_id = request.material_id;
    let key = topic_command_key(principal_id, REFRESH, topic_id, request.command_id);
    let digest = refresh_digest(topic_id, material_id, request.expected_version);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            refresh_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let fold = Fold::from_snapshot(&snapshot);
    let material = fold
        .materials
        .get(&material_id)
        .filter(|_| allowed_materials(principal_id, &snapshot, &fold).contains(&material_id))
        .ok_or_else(material_unavailable)?;
    let registration = &material.registration;
    if registration.registered_by != principal_id {
        return Err(invalid(ONLINE_REFRESH_NOT_REGISTRANT));
    }
    if material.malformed() {
        return Err(WorkbenchError::Unavailable);
    }
    if material.withdrawal.is_some() {
        return Err(domain_error(source::SourceError::Withdrawn));
    }
    if registration.connector.is_none() {
        return Err(invalid(ONLINE_REFRESH_NO_SOURCE));
    }
    if is_git(registration) {
        return Err(invalid(GIT_REFRESH_UNAVAILABLE));
    }
    let loaded = scopes(ports, topic_id).await?;
    let permitted = loaded.permitted();
    let current = material
        .current_connector()
        .filter(|source| {
            source
                .grant
                .is_some_and(|grant| loaded.state.same_scope_is_active(&source.connection, grant))
        })
        .ok_or_else(|| invalid(ONLINE_IMPORT_SCOPE_REVOKED))?;
    if material.is_unconfirmed() {
        return Err(invalid(ONLINE_REFRESH_UNCONFIRMED));
    }
    if material.version != request.expected_version {
        return Err(WorkbenchError::Conflict);
    }
    let version = material.version;
    let address_text = match &registration.original_location {
        Some(location) => ports.content.get(location).await?,
        None => None,
    }
    .ok_or(WorkbenchError::Unavailable)?;
    let state = material_state(&snapshot, material_id);
    let newer_waiting = state.pending_upstream.is_some();
    let Some(connection) = ports.fetch.config().web(&current.connection) else {
        return Ok((
            RefreshOnlineMaterialWire {
                reason: Some(ConnectorIssue::ConnectionNotConfigured.describe().into()),
                ..answer(RefreshOnlineOutcomeWire::Unchanged, newer_waiting, version)
            },
            false,
        ));
    };
    let normalized = normalize_address(&address_text).map_err(|_| WorkbenchError::Unavailable)?;
    let address = admit(connection, normalized).map_err(refused)?;
    let grant = permitted
        .permits(&connection.id, &address)
        .ok_or_else(not_allowed)?;
    let fetched = match attempt(ports, principal_id, connection, &address, &permitted).await? {
        Attempt::Fetched(document) => document,
        Attempt::Failed(ConnectorIssue::AccessDenied | ConnectorIssue::NotFound) => {
            let mut writes = Vec::with_capacity(1);
            let reason = content(&mut writes, ports.ids, ONLINE_ACCESS_LOST_REASON.to_owned());
            let lost = match source::decide_report_access_lost(
                &state,
                source::ReportMaterialAccessLost {
                    material_id,
                    topic_id,
                    reported_by: principal_id,
                    reason,
                },
            ) {
                Ok(lost) => lost,
                Err(source::SourceError::AccessLossAlreadyRecorded) => {
                    unmoved(ports, &snapshot, material_id, loaded.version).await?;
                    return Ok((
                        answer(
                            RefreshOnlineOutcomeWire::StillUnavailable,
                            newer_waiting,
                            version,
                        ),
                        false,
                    ));
                }
                Err(error) => return Err(domain_error(error)),
            };
            let result_bytes = serde_json::to_vec(&answer(
                RefreshOnlineOutcomeWire::AccessLost,
                newer_waiting,
                version,
            ))
            .map_err(|_| WorkbenchError::Unavailable)?;
            let receipt = commit_through_workbench(
                Judged {
                    ports: *ports,
                    principal,
                    principal_id,
                    snapshot: &snapshot,
                    fold: &fold,
                    key,
                    digest,
                    scope_version: loaded.version,
                    material_id,
                },
                DomainEvent::MaterialAccessLost(lost),
                writes,
                result_bytes,
            )
            .await?;
            return Ok((
                refresh_receipt(&receipt.result_bytes, receipt.cursor_tokens)?,
                false,
            ));
        }
        Attempt::Failed(issue) => {
            unmoved(ports, &snapshot, material_id, loaded.version).await?;
            return Ok((
                RefreshOnlineMaterialWire {
                    reason: Some(issue.describe().into()),
                    ..answer(RefreshOnlineOutcomeWire::Unchanged, newer_waiting, version)
                },
                false,
            ));
        }
    };
    let collected_at_micros = ports.clock.now_micros();
    let in_use = current.body_sha256;
    let restored = state.access_lost_by.contains(&principal_id);
    // An observation whose own grant is gone can never be adopted, so the
    // same text found again under a grant that still allows it replaces it.
    let stuck = material.pending_upstream.as_ref().is_some_and(|pending| {
        !pending.connector.grant.is_some_and(|grant| {
            loaded
                .state
                .same_scope_is_active(&pending.connector.connection, grant)
        })
    });
    let observed = stuck || state.known_upstream != Some(fetched.sha256);
    let newer_after = in_use != Some(fetched.sha256);
    let outcome = match (restored, observed, newer_after, newer_waiting) {
        (true, ..) => RefreshOnlineOutcomeWire::AccessRestored,
        (false, true, true, _) => RefreshOnlineOutcomeWire::NewerVersion,
        (false, false, _, true) => RefreshOnlineOutcomeWire::StillNewer,
        _ => RefreshOnlineOutcomeWire::UpToDate,
    };
    if !restored && !observed {
        unmoved(ports, &snapshot, material_id, loaded.version).await?;
        return Ok((answer(outcome, newer_after, version), false));
    }
    let mut writes = Vec::with_capacity(2);
    let mut events = Vec::with_capacity(2);
    if restored {
        events.push(DomainEvent::MaterialAccessRestored(
            MaterialAccessRestored {
                schema_version: 1,
                material_id,
                topic_id,
                restored_by: principal_id,
            },
        ));
    }
    if observed {
        let body = content(&mut writes, ports.ids, fetched.text);
        let marker = content(&mut writes, ports.ids, fetched.revision);
        let observation = MaterialUpstreamChanged {
            schema_version: 1,
            material_id,
            topic_id,
            observed_by: principal_id,
            compared_version: version,
            body,
            connector: ConnectorSource {
                kind: ConnectorKind::Web,
                connection: connection.id.clone(),
                provider: current.provider.clone(),
                boundary: connection.boundary,
                collected_at_micros,
                version: Some(fetched.version),
                format: Some(fetched.format),
                body_sha256: Some(fetched.sha256),
                issue: None,
                revision: Some(marker),
                grant: Some(grant),
                git: None,
            },
        };
        if !observation.is_intrinsically_valid() {
            return Err(WorkbenchError::Unavailable);
        }
        events.push(DomainEvent::MaterialUpstreamChanged(observation));
    }
    let result_bytes = serde_json::to_vec(&answer(outcome, newer_after, version))
        .map_err(|_| WorkbenchError::Unavailable)?;
    let command_id = key.key;
    let recorded_at = ports.clock.now_micros();
    let events = events
        .into_iter()
        .map(|event| RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: ports.ids.next_event_id(),
                causation_id: command_id,
                correlation_id: command_id,
                actor: principal.actor.clone(),
                recorded_at,
                stream_id: material_id,
                payload: crate::canonicalize(&event),
            },
            event,
        })
        .collect();
    let committed = ports
        .commit
        .commit(CommitBatch {
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: topic_id,
                    version: snapshot.access.facts.version,
                },
                ExpectedStreamVersion {
                    stream_id: connector_scope_stream_id(topic_id),
                    version: loaded.version,
                },
                ExpectedStreamVersion {
                    stream_id: material_id,
                    version: fold.versions.get(&material_id).copied().unwrap_or_default(),
                },
            ],
            topic_guard: None,
            events,
            content_writes: writes,
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes,
            },
        })
        .await?;
    Ok((
        refresh_receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}

/// Adopts the newer version the registrant reviewed: the observed text
/// becomes the next version through the workbench's revision path. Nothing
/// is fetched.
pub async fn adopt_online_material_version(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: AdoptOnlineVersionRequestWire,
) -> Result<AdoptOnlineVersionWire, WorkbenchError> {
    let topic_id = request.topic_id;
    observe::command(
        SERVICE,
        ADOPT,
        topic_id,
        adopt_inner(ports, principal, request),
    )
    .await
}

/// Order: person, raw validation, key and digest, command guard and member
/// snapshot, replay (after authorization), visibility, registrant,
/// withdrawal, active share, scope, the registrant's open access loss, the
/// observation and its digest, the expected version, the observed text and
/// one commit through the revision path.
async fn adopt_inner(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: AdoptOnlineVersionRequestWire,
) -> Result<(AdoptOnlineVersionWire, bool), WorkbenchError> {
    let principal_id = person(principal, ONLINE_ADOPT_NOT_HUMAN)?;
    if request.expected_version == 0 {
        return Err(material_unavailable());
    }
    let reviewed =
        ContentDigest::parse(&request.sha256).map_err(|_| invalid(ONLINE_ADOPT_STALE))?;
    let topic_id = request.topic_id;
    let material_id = request.material_id;
    let key = topic_command_key(principal_id, ADOPT, topic_id, request.command_id);
    let digest = adopt_digest(topic_id, material_id, request.expected_version, &reviewed);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            adopt_receipt(&stored.result_bytes, stored.cursor_tokens)?,
            true,
        ));
    }
    let fold = Fold::from_snapshot(&snapshot);
    let material = fold
        .materials
        .get(&material_id)
        .filter(|_| allowed_materials(principal_id, &snapshot, &fold).contains(&material_id))
        .ok_or_else(material_unavailable)?;
    let registration = &material.registration;
    if registration.registered_by != principal_id {
        return Err(invalid(ONLINE_ADOPT_NOT_REGISTRANT));
    }
    if material.malformed() {
        return Err(WorkbenchError::Unavailable);
    }
    if material.withdrawal.is_some() {
        return Err(domain_error(source::SourceError::Withdrawn));
    }
    if registration.connector.is_none() {
        return Err(invalid(ONLINE_ADOPT_NO_NEWER));
    }
    if is_git(registration) {
        return Err(invalid(GIT_ADOPT_UNAVAILABLE));
    }
    // The existing revision rule, stated here because this path builds the
    // revision itself.
    if registration.audience == MaterialAudience::Registrant
        && AccessService::<dyn AccessReadPort>::sharing_states(&snapshot)
            .iter()
            .any(|state| {
                !state.stopped
                    && state.share.as_ref().is_some_and(|share| {
                        matches!(
                            share.item,
                            ideapot_domain::sharing::SharedItem::Material { material_id: id }
                                if id == material_id
                        )
                    })
            })
    {
        return Err(invalid(ONLINE_ADOPT_SHARED));
    }
    let loaded = scopes(ports, topic_id).await?;
    let active = |source: &ConnectorSource| {
        source
            .grant
            .is_some_and(|grant| loaded.state.same_scope_is_active(&source.connection, grant))
    };
    if !material.current_connector().is_some_and(active) {
        return Err(invalid(ONLINE_IMPORT_SCOPE_REVOKED));
    }
    if material
        .access_losses
        .iter()
        .any(|loss| loss.by == principal_id)
    {
        return Err(invalid(ONLINE_ADOPT_UNAVAILABLE));
    }
    let pending = material
        .pending_upstream
        .as_ref()
        .ok_or_else(|| invalid(ONLINE_ADOPT_NO_NEWER))?;
    if pending.connector.body_sha256 != Some(reviewed) {
        return Err(invalid(ONLINE_ADOPT_STALE));
    }
    if !active(&pending.connector) {
        return Err(invalid(ONLINE_IMPORT_SCOPE_REVOKED));
    }
    if material.version != request.expected_version {
        return Err(WorkbenchError::Conflict);
    }
    let text = ports
        .content
        .get(&pending.body)
        .await?
        .ok_or(WorkbenchError::Unavailable)?;
    let marker_text = match &pending.connector.revision {
        Some(marker) => ports.content.get(marker).await?,
        None => None,
    }
    .ok_or(WorkbenchError::Unavailable)?;
    let mut writes = Vec::with_capacity(3);
    let body = content(&mut writes, ports.ids, text);
    let reason = content(&mut writes, ports.ids, ONLINE_ADOPT_REASON.to_owned());
    let marker = content(&mut writes, ports.ids, marker_text);
    let state = material_state(&snapshot, material_id);
    let revised = source::decide_revise_material(
        &state,
        source::ReviseMaterial {
            material_id,
            topic_id,
            version: request.expected_version,
            body,
            reason,
            revised_by: principal_id,
            attachment: None,
            connector: Some(ConnectorSource {
                revision: Some(marker),
                ..pending.connector.clone()
            }),
        },
    )
    .map_err(domain_error)?;
    let result_bytes = serde_json::to_vec(&AdoptOnlineVersionWire {
        version: revised.version,
        cursor: String::new(),
    })
    .map_err(|_| WorkbenchError::Unavailable)?;
    let receipt = commit_through_workbench(
        Judged {
            ports: *ports,
            principal,
            principal_id,
            snapshot: &snapshot,
            fold: &fold,
            key,
            digest,
            scope_version: loaded.version,
            material_id,
        },
        DomainEvent::MaterialRevised(revised),
        writes,
        result_bytes,
    )
    .await?;
    Ok((
        adopt_receipt(&receipt.result_bytes, receipt.cursor_tokens)?,
        false,
    ))
}
