// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Online material (epic 11 connector tracer): the allowed sources, a
//! no-write preview of one fetched document and the command that registers
//! it as a registrant-only material.
//!
//! The registration re-fetches the document and records it only when it is
//! byte-for-byte what the member previewed (SHA-256 of the normalized text),
//! so nothing is stored between preview and registration. Order of
//! `register_online_material`: person check, input validation that needs no
//! port, idempotency key and digest, command guard and one member snapshot
//! (`not found` for a non-member or a missing topic), idempotent replay
//! (served only after that authorization, with no new fetch), connection and
//! origin check, fetch, expectation, domain decision, one atomic commit. The
//! batch declares the topic stream at the snapshot's version and the new
//! material stream; a topic change during the fetch (a removed member
//! included) is a `Conflict` with nothing written.
//!
//! No address, connection name, status, header or body is logged, put in a
//! span or put in an error sentence; a refusal and a failure are closed
//! values with fixed sentences.
mod digest;
mod normalize;

use super::topic_command::{member_snapshot, person, raw_line, topic_command_key};
use super::workbench::{content, domain_error, WorkbenchError};
use crate::connectors_config::{admit, normalize_address, AddressProblem, WebConnection};
use crate::input_budget::input_budget;
use crate::ports::connector::{ConnectorFetchPort, WebFetchOutcome, WebFetchRequest};
use crate::{
    AccessReadPort, AccessService, ClockPort, CommitBatch, CommitPort, ConnectorIssue,
    ConnectorKind, ConnectorSource, ContentDigest, DomainEvent, ExpectedStreamVersion, IdPort,
    IdempotencyRecord, MaterialAudience, Principal, RecordedDomainEvent, Uuid, WorkbenchReadPort,
};
use digest::{register_digest, Expectation};
use ideapot_kernel::hashchain::EventHeader;
use ideapot_wire::connector::{
    online_address_problem, online_refetch_failed, OnlineExpectationWire,
    OnlineMaterialPreviewRequestWire, OnlineMaterialPreviewWire, OnlineMaterialReceiptWire,
    OnlineMaterialRegisterWire, OnlineSourceWire, OnlineSourcesWire, ONLINE_ADDRESS_NOT_ALLOWED,
    ONLINE_CHANGED, ONLINE_CHOOSE_SOURCE, ONLINE_NOT_HUMAN, ONLINE_NOW_FETCHABLE,
    ONLINE_PREVIEW_FIRST, ONLINE_TITLE_CONTROL, ONLINE_TITLE_EMPTY, ONLINE_TITLE_MAX_CHARS,
    ONLINE_TITLE_TOO_LONG,
};
use normalize::{document, Document};

const SERVICE: &str = "connector";
const SOURCES: &str = "ListOnlineSources";
const PREVIEW: &str = "PreviewOnlineMaterial";
const REGISTER: &str = "RegisterOnlineMaterial";

/// The ports the online-material service reads, fetches and commits through.
#[derive(Clone, Copy)]
pub struct ConnectorPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
    pub access: &'a dyn AccessReadPort,
    pub fetch: &'a dyn ConnectorFetchPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

fn refused(problem: AddressProblem) -> WorkbenchError {
    WorkbenchError::Invalid(problem.message().into())
}

fn not_allowed() -> WorkbenchError {
    WorkbenchError::Invalid(ONLINE_ADDRESS_NOT_ALLOWED.into())
}

/// The connection field every fetching command starts with.
fn chosen(connection: &str) -> Result<&str, WorkbenchError> {
    if connection.is_empty() {
        return Err(WorkbenchError::Invalid(ONLINE_CHOOSE_SOURCE.into()));
    }
    Ok(connection)
}

/// An address checked as far as the browser can, so a rejected input makes no
/// port call; the rest of the check needs the connection and comes after
/// authorization.
fn precheck(raw_address: &str) -> Result<(), WorkbenchError> {
    online_address_problem(raw_address).map_or(Ok(()), |sentence| {
        Err(WorkbenchError::Invalid(sentence.into()))
    })
}

/// The connection and origin check, for an authorized member only: an unknown
/// connection id and an address outside its origins are the same refusal.
fn admitted<'a>(
    fetch: &'a dyn ConnectorFetchPort,
    connection: &str,
    address: crate::connectors_config::NormalizedAddress,
) -> Result<(&'a WebConnection, crate::connectors_config::CheckedAddress), WorkbenchError> {
    let connection = fetch.config().web(connection).ok_or_else(not_allowed)?;
    let address = admit(connection, address).map_err(refused)?;
    Ok((connection, address))
}

/// Why a document is not available right now.
enum Attempt {
    Fetched(Document),
    Failed(ConnectorIssue),
}

/// One fetch inside the web budget, then normalization. A refusal is an
/// error and never an [`Attempt`]; a failure is a recordable reason.
async fn attempt(
    fetch: &dyn ConnectorFetchPort,
    connection: &WebConnection,
    address: &crate::connectors_config::CheckedAddress,
) -> Result<Attempt, WorkbenchError> {
    let budget = &input_budget().web;
    match fetch
        .fetch_web(WebFetchRequest {
            connection,
            address,
            budget,
        })
        .await
    {
        WebFetchOutcome::Refused => Err(not_allowed()),
        WebFetchOutcome::Failed(issue) => Ok(Attempt::Failed(issue)),
        WebFetchOutcome::Fetched(body) => Ok(match document(body, budget) {
            Ok(document) => Attempt::Fetched(document),
            Err(issue) => Attempt::Failed(issue),
        }),
    }
}

/// The connections a member of the topic may fetch from. A non-member and a
/// missing topic are the same `not found`.
pub async fn online_sources(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    topic_id: Uuid,
) -> Result<OnlineSourcesWire, WorkbenchError> {
    super::observe::command(SERVICE, SOURCES, topic_id, async {
        let principal_id = person(principal, ONLINE_NOT_HUMAN)?;
        authorize(ports, principal_id, topic_id).await?;
        let sources = ports
            .fetch
            .config()
            .connections()
            .iter()
            .map(|connection| OnlineSourceWire {
                connection: connection.id.clone(),
                label: connection.label.clone(),
                boundary: connection.boundary.describe().into(),
                origins: connection.origin_texts(),
            })
            .collect();
        Ok((OnlineSourcesWire { sources }, false))
    })
    .await
}

/// One light access judgment: the member is allowed to use the topic.
async fn authorize(
    ports: &ConnectorPorts<'_>,
    principal_id: Uuid,
    topic_id: Uuid,
) -> Result<(), WorkbenchError> {
    let snapshot = ports
        .access
        .topic_access_snapshot(topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if AccessService::<dyn AccessReadPort>::topic_decision(principal_id, &snapshot).allowed {
        Ok(())
    } else {
        Err(WorkbenchError::NotFound)
    }
}

/// Fetches and shows what registering would store. Writes nothing and
/// records nothing; a failed fetch is an `unconfirmed` preview, never an
/// empty document.
pub async fn preview_online_material(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: OnlineMaterialPreviewRequestWire,
) -> Result<OnlineMaterialPreviewWire, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(SERVICE, PREVIEW, topic_id, async {
        let principal_id = person(principal, ONLINE_NOT_HUMAN)?;
        let connection_id = chosen(&request.connection)?;
        precheck(&request.address)?;
        let normalized = normalize_address(&request.address).map_err(refused)?;
        authorize(ports, principal_id, topic_id).await?;
        let (connection, address) = admitted(ports.fetch, connection_id, normalized)?;
        let preview = match attempt(ports.fetch, connection, &address).await? {
            Attempt::Fetched(document) => {
                let collected_at_micros = ports.clock.now_micros();
                let shown = address.display();
                OnlineMaterialPreviewWire::Fetched {
                    address: shown.into(),
                    final_address: (document.final_address != shown)
                        .then(|| document.final_address.clone()),
                    source: connection.label.clone(),
                    boundary: connection.boundary.describe().into(),
                    collected_at_micros,
                    version_kind: version_kind_label(document.version).into(),
                    version: document.etag().map(str::to_owned),
                    sha256: document.sha256.to_string(),
                    format: document.format.describe().into(),
                    size_bytes: document.size_bytes,
                    chars: document.chars,
                    body: document.text,
                }
            }
            Attempt::Failed(issue) => OnlineMaterialPreviewWire::Unconfirmed {
                address: address.display().into(),
                source: connection.label.clone(),
                boundary: connection.boundary.describe().into(),
                collected_at_micros: ports.clock.now_micros(),
                reason: issue.describe().into(),
            },
        };
        Ok((preview, false))
    })
    .await
}

/// `ETag` or `content digest`, as the preview and S-05 name the version kind.
pub fn version_kind_label(version: crate::ConnectorVersion) -> &'static str {
    match version {
        crate::ConnectorVersion::ETag => "ETag",
        crate::ConnectorVersion::ContentDigest => "content digest",
    }
}

/// Registers the previewed document, or an unconfirmed material when the
/// fetch still fails and the member asked for that.
pub async fn register_online_material(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: OnlineMaterialRegisterWire,
) -> Result<OnlineMaterialReceiptWire, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        SERVICE,
        REGISTER,
        topic_id,
        register_inner(ports, principal, request),
    )
    .await
}

fn receipt(
    result: &[u8],
    cursors: Vec<String>,
) -> Result<OnlineMaterialReceiptWire, WorkbenchError> {
    let mut receipt: OnlineMaterialReceiptWire =
        serde_json::from_slice(result).map_err(|_| WorkbenchError::Unavailable)?;
    receipt.cursor = cursors
        .into_iter()
        .last()
        .ok_or(WorkbenchError::Unavailable)?;
    Ok(receipt)
}

async fn register_inner(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: OnlineMaterialRegisterWire,
) -> Result<(OnlineMaterialReceiptWire, bool), WorkbenchError> {
    let principal_id = person(principal, ONLINE_NOT_HUMAN)?;
    let connection_id = chosen(&request.connection)?;
    precheck(&request.address)?;
    let title = raw_line(
        &request.title,
        ONLINE_TITLE_MAX_CHARS,
        [
            ONLINE_TITLE_EMPTY,
            ONLINE_TITLE_CONTROL,
            ONLINE_TITLE_TOO_LONG,
        ],
    )?;
    let expectation = match &request.expectation {
        OnlineExpectationWire::Fetched { sha256 } => Expectation::Fetched(
            ContentDigest::parse(sha256)
                .map_err(|_| WorkbenchError::Invalid(ONLINE_PREVIEW_FIRST.into()))?,
        ),
        OnlineExpectationWire::Unconfirmed => Expectation::Unconfirmed,
    };
    let normalized = normalize_address(&request.address).map_err(refused)?;
    let topic_id = request.topic_id;
    let key = topic_command_key(principal_id, REGISTER, topic_id, request.command_id);
    let digest = register_digest(
        topic_id,
        connection_id,
        normalized.as_str(),
        title,
        &expectation,
    );
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    // Authorized above, so a replay is served only to a current member.
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((receipt(&stored.result_bytes, stored.cursor_tokens)?, true));
    }
    let (connection, address) = admitted(ports.fetch, connection_id, normalized)?;
    let attempted = attempt(ports.fetch, connection, &address).await?;
    let collected_at_micros = ports.clock.now_micros();
    let mut writes = Vec::with_capacity(5);
    let title = content(&mut writes, ports.ids, title.to_owned());
    let (body, source_revision, version, format, body_sha256, issue) =
        match (expectation, attempted) {
            (Expectation::Fetched(previewed), Attempt::Fetched(document)) => {
                if document.sha256 != previewed {
                    return Err(WorkbenchError::Invalid(ONLINE_CHANGED.into()));
                }
                let revision = content(&mut writes, ports.ids, document.revision.clone());
                (
                    content(&mut writes, ports.ids, document.text),
                    Some(revision),
                    Some(document.version),
                    Some(document.format),
                    Some(document.sha256),
                    None,
                )
            }
            (Expectation::Fetched(_), Attempt::Failed(issue)) => {
                return Err(WorkbenchError::Invalid(online_refetch_failed(
                    issue.describe(),
                )));
            }
            (Expectation::Unconfirmed, Attempt::Fetched(_)) => {
                return Err(WorkbenchError::Invalid(ONLINE_NOW_FETCHABLE.into()));
            }
            (Expectation::Unconfirmed, Attempt::Failed(issue)) => (
                content(&mut writes, ports.ids, String::new()),
                None,
                None,
                None,
                None,
                Some(issue),
            ),
        };
    let original_location = content(&mut writes, ports.ids, address.display().to_owned());
    let provider = content(&mut writes, ports.ids, connection.label.clone());
    let material_id = ports.ids.next_uuid();
    let event = ideapot_domain::source::decide(
        &ideapot_domain::source::MaterialState::default(),
        ideapot_domain::source::RegisterMaterial {
            material_id,
            topic_id,
            title,
            body,
            original_location: Some(original_location),
            source_revision,
            authored_at_micros: None,
            audience: MaterialAudience::Registrant,
            registered_by: principal_id,
            attachment: None,
            offline: None,
            connector: Some(ConnectorSource {
                kind: ConnectorKind::Web,
                connection: connection.id.clone(),
                provider,
                boundary: connection.boundary,
                collected_at_micros,
                version,
                format,
                body_sha256,
                issue,
            }),
        },
    )
    .map_err(domain_error)?;
    let event = DomainEvent::MaterialRegistered(event);
    let result_bytes = serde_json::to_vec(&OnlineMaterialReceiptWire {
        material_id,
        cursor: String::new(),
    })
    .map_err(|_| WorkbenchError::Unavailable)?;
    let command_id = key.key;
    let committed = ports
        .commit
        .commit(CommitBatch {
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: topic_id,
                    version: snapshot.access.facts.version,
                },
                ExpectedStreamVersion {
                    stream_id: material_id,
                    version: 0,
                },
            ],
            topic_guard: None,
            events: vec![RecordedDomainEvent {
                header: EventHeader {
                    schema_version: 1,
                    event_id: ports.ids.next_event_id(),
                    causation_id: command_id,
                    correlation_id: command_id,
                    actor: principal.actor.clone(),
                    recorded_at: ports.clock.now_micros(),
                    stream_id: material_id,
                    payload: crate::canonicalize(&event),
                },
                event,
            }],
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
        receipt(&committed.result_bytes, committed.cursor_tokens)?,
        false,
    ))
}
