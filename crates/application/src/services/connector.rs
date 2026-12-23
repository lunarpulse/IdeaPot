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
//! (served only after that authorization, with no new fetch), scope decision
//! (the topic's connector scope stream read at one version, every body
//! verified; an address outside the connection's origins and the active
//! grants is the one policy refusal, before any request), connection and
//! origin check, fetch, expectation, domain decision, one atomic commit. The
//! batch declares the topic stream at the snapshot's version, the scope stream
//! at the version the decision read and the new material stream; a topic or
//! scope change during the fetch (a removed member or a revoked grant
//! included) is a `Conflict` with nothing written. A preview reads the scope
//! stream again after its fetch and drops the document when the address is
//! no longer inside a grant. The material records the permitting grant.
//!
//! No address, connection name, status, header or body is logged, put in a
//! span or put in an error sentence; a refusal and a failure are closed
//! values with fixed sentences.
pub mod admission;
mod conversation;
mod diff;
mod digest;
mod git;
mod normalize;
mod refresh;

pub use conversation::{
    conversation_events_only, conversation_sources, preview_conversation, register_conversation,
    render_conversation, RenderedConversation,
};
pub use diff::compare_online_versions;
pub use git::{git_sources, preview_git_document, register_git_document};
pub use refresh::{adopt_online_material_version, refresh_online_material};

use super::connector_scope::{load_scopes, LoadedScopes};
use super::topic_command::{member_snapshot, person, raw_line, topic_command_key};
use super::workbench::{allowed_materials, commit_workbench_batch, Fold, WorkbenchBatch};
use super::workbench::{content, domain_error, WorkbenchError};
use crate::connectors_config::{
    admit, normalize_address, AddressProblem, ConnectorAuth, WebConnection,
};
use crate::input_budget::{input_budget, WebBudget};
use crate::ports::connector::{
    ConnectorFetchPort, ConnectorSecret, PermittedWebScopes, WebFetchOutcome, WebFetchRequest,
};
use crate::ports::connector::{PermittedChannelScopes, PermittedGitScopes};
use crate::{
    AccessReadPort, AccessService, ClockPort, CommitBatch, CommitPort, ConnectorIssue,
    ConnectorKind, ConnectorSource, ContentDigest, DomainEvent, ExpectedStreamVersion, IdPort,
    IdempotencyRecord, LedgerReaderPort, MaterialAudience, Principal, RecordedDomainEvent, Uuid,
    WorkbenchReadPort,
};
use crate::{ContentRef, ContentWrite, IdempotencyKey, WorkbenchSnapshot};
use admission::ConnectorAdmission;
use async_trait::async_trait;
use digest::import_again_digest;
use digest::{register_digest, Expectation};
use ideapot_domain::connector::connector_scope_stream_id;
use ideapot_kernel::hashchain::EventHeader;
use ideapot_wire::connector::{
    online_address_problem, OnlineExpectationWire, OnlineMaterialPreviewRequestWire,
    OnlineMaterialPreviewWire, OnlineMaterialReceiptWire, OnlineMaterialRegisterWire,
    OnlineSourceWire, OnlineSourcesWire, ONLINE_TITLE_MAX_CHARS,
};
use ideapot_wire::connector::{
    ImportOnlineMaterialAgainRequestWire, ImportOnlineMaterialAgainWire, ImportOnlineOutcomeWire,
    ONLINE_IMPORT_AGAIN_REASON,
};
use ideapot_wire::{ConnectorIssueWire, MessageCodeWire, RefusalFieldWire};
use normalize::{document, Document};
use std::collections::BTreeMap;
use std::time::Duration;
use tokio::time::{timeout_at, Instant};

const SERVICE: &str = "connector";
const SOURCES: &str = "ListOnlineSources";
const PREVIEW: &str = "PreviewOnlineMaterial";
const REGISTER: &str = "RegisterOnlineMaterial";
const IMPORT_AGAIN: &str = "ImportOnlineMaterialAgain";

/// The ports the online-material service reads, fetches and commits through.
#[derive(Clone, Copy)]
pub struct ConnectorPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: &'a dyn WorkbenchReadPort,
    pub access: &'a dyn AccessReadPort,
    pub fetch: &'a dyn ConnectorFetchPort,
    pub ids: &'a dyn IdPort,
    /// Reads the stored original address of a recorded material.
    pub content: &'a dyn crate::ContentStorePort,
    /// Reads the topic's connector scope stream (11.4).
    pub ledger: &'a dyn LedgerReaderPort,
    /// The shared fetch limits; the process-wide one in operation.
    pub admission: &'a ConnectorAdmission,
    pub clock: &'a dyn ClockPort,
}

fn refused(problem: AddressProblem) -> WorkbenchError {
    WorkbenchError::Invalid(problem.code())
}

fn not_allowed() -> WorkbenchError {
    WorkbenchError::Invalid(MessageCodeWire::OnlineAddressNotAllowed)
}

/// The topic's scope grants, every active body read back and verified
/// (`Unavailable` when any is missing, corrupt or contradicts the stream).
/// Read before the connection is even looked at, so what a refusal costs
/// does not depend on the address.
async fn scopes(
    ports: &ConnectorPorts<'_>,
    topic_id: Uuid,
) -> Result<LoadedScopes, WorkbenchError> {
    load_scopes(ports.ledger, ports.content, topic_id)
        .await
        .map_err(|_| WorkbenchError::Unavailable)
}

/// The connection field every fetching command starts with.
fn chosen(connection: &str) -> Result<&str, WorkbenchError> {
    if connection.is_empty() {
        return Err(WorkbenchError::Invalid(MessageCodeWire::Choose {
            field: RefusalFieldWire::OnlineSource,
        }));
    }
    Ok(connection)
}

/// An address checked as far as the browser can, so a rejected input makes no
/// port call; the rest of the check needs the connection and comes after
/// authorization.
fn precheck(raw_address: &str) -> Result<(), WorkbenchError> {
    online_address_problem(raw_address).map_or(Ok(()), |code| Err(WorkbenchError::Invalid(code)))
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

/// How the shared credential flow reads an outcome of either connector kind.
trait Judged: Sized {
    /// The provider refused the credential (or its absence).
    fn denied(&self) -> bool;
    fn failed(issue: ConnectorIssue) -> Self;
}

impl Judged for WebFetchOutcome {
    fn denied(&self) -> bool {
        matches!(self, Self::Failed(ConnectorIssue::AccessDenied))
    }

    fn failed(issue: ConnectorIssue) -> Self {
        Self::Failed(issue)
    }
}

/// One read of a document with whatever credential the flow supplies, judged
/// before normalization. A document that carries any of `forbidden` back (the
/// value sent and every value read earlier in this attempt) is not a
/// document: nothing is kept of a response that echoes a credential.
#[async_trait]
trait Read: Sync {
    type Outcome: Judged + Send;

    async fn read(
        &self,
        credential: Option<&ConnectorSecret>,
        forbidden: &[&ConnectorSecret],
        timeout_ms: u64,
    ) -> Self::Outcome;
}

struct WebRead<'a> {
    fetch: &'a dyn ConnectorFetchPort,
    connection: &'a WebConnection,
    address: &'a crate::connectors_config::CheckedAddress,
    permitted: &'a PermittedWebScopes,
    budget: &'a WebBudget,
}

#[async_trait]
impl Read for WebRead<'_> {
    type Outcome = WebFetchOutcome;

    async fn read(
        &self,
        credential: Option<&ConnectorSecret>,
        forbidden: &[&ConnectorSecret],
        timeout_ms: u64,
    ) -> WebFetchOutcome {
        // The member's own address must not carry a credential in any form: a
        // policy refusal before any request, so it is never echoed or recorded.
        if forbidden
            .iter()
            .any(|secret| secret.appears_in_field(self.address.request_url()))
        {
            return WebFetchOutcome::Refused;
        }
        let budget = WebBudget {
            timeout_ms,
            ..self.budget.clone()
        };
        let outcome = self
            .fetch
            .fetch_web(WebFetchRequest {
                connection: self.connection,
                address: self.address,
                budget: &budget,
                credential,
                forbidden,
                permitted: self.permitted,
            })
            .await;
        match outcome {
            WebFetchOutcome::Fetched(body) if body.echoes(forbidden) => {
                WebFetchOutcome::Failed(ConnectorIssue::InvalidResponse)
            }
            outcome => outcome,
        }
    }
}

/// One read inside `timeout_ms`, with the connection's credential.
///
/// The admission permit is the claim on the shared limits for the read alone:
/// it is refused at once, before any network call, and released when the
/// read ends or its future is dropped.
///
/// A `bearer` connection's secret file is read here and nowhere else: once
/// per read, after authorization, replay, the policy check and admission,
/// and just before the request (so a refused request never touches the
/// file). A file that cannot be used, or is not read within the time limit,
/// is `CredentialsMissing` with no request sent. A provider denial reads the
/// file once more and, only when the value changed (the operator rotated it
/// meanwhile), tries once more inside the same permit; an unchanged value, a
/// failed or late re-read and a spent time limit all stay `AccessDenied`.
///
/// One monotonic deadline (`timeout_ms` from the admitted start) bounds the
/// credential reads and both requests together, whatever the application
/// clock does: every await below is cut at it. The value is dropped when
/// this function returns.
async fn credentialed<R: Read>(
    ports: &ConnectorPorts<'_>,
    member: Uuid,
    connection_id: &str,
    auth: &ConnectorAuth,
    timeout_ms: u64,
    read: &R,
) -> Result<R::Outcome, WorkbenchError> {
    let _permit = ports
        .admission
        .admit(member, connection_id, ports.clock.now_micros())
        .map_err(|refusal| WorkbenchError::Invalid(refusal.code()))?;
    let deadline = Instant::now() + Duration::from_millis(timeout_ms);
    let first = match auth {
        ConnectorAuth::None => None,
        ConnectorAuth::Bearer { secret_file } => {
            match timeout_at(deadline, ports.fetch.credentials().read(secret_file)).await {
                Ok(Ok(secret)) => Some(secret),
                _ => {
                    return Ok(<R::Outcome as Judged>::failed(
                        ConnectorIssue::CredentialsMissing,
                    ))
                }
            }
        }
    };
    let mut outcome = match timeout_at(
        deadline,
        read.read(
            first.as_ref(),
            &first.iter().collect::<Vec<_>>(),
            timeout_ms,
        ),
    )
    .await
    {
        Ok(outcome) => outcome,
        Err(_) => <R::Outcome as Judged>::failed(ConnectorIssue::TimedOut),
    };
    if let (true, ConnectorAuth::Bearer { secret_file }, Some(first)) =
        (outcome.denied(), auth, first.as_ref())
    {
        if let Ok(Ok(second)) =
            timeout_at(deadline, ports.fetch.credentials().read(secret_file)).await
        {
            let left_ms = u64::try_from(
                deadline
                    .saturating_duration_since(Instant::now())
                    .as_millis(),
            )
            .unwrap_or(u64::MAX);
            if !first.same_value(&second) && left_ms > 0 {
                // Both values stay forbidden in the retry's response.
                outcome = match timeout_at(
                    deadline,
                    read.read(Some(&second), &[first, &second], left_ms),
                )
                .await
                {
                    Ok(outcome) => outcome,
                    Err(_) => <R::Outcome as Judged>::failed(ConnectorIssue::TimedOut),
                };
            }
        }
    }
    Ok(outcome)
}

/// One fetch inside the web budget, then normalization. A refusal is an
/// error and never an [`Attempt`]; a failure is a recordable reason.
async fn attempt(
    ports: &ConnectorPorts<'_>,
    member: Uuid,
    connection: &WebConnection,
    address: &crate::connectors_config::CheckedAddress,
    permitted: &PermittedWebScopes,
) -> Result<Attempt, WorkbenchError> {
    let budget = &input_budget().web;
    let read = WebRead {
        fetch: ports.fetch,
        connection,
        address,
        permitted,
        budget,
    };
    let outcome = credentialed(
        ports,
        member,
        &connection.id,
        &connection.auth,
        budget.timeout_ms,
        &read,
    )
    .await?;
    match outcome {
        WebFetchOutcome::Refused => Err(not_allowed()),
        WebFetchOutcome::Failed(issue) => Ok(Attempt::Failed(issue)),
        WebFetchOutcome::Fetched(mut body) => {
            // A provider-chosen `ETag` is a free-text field that could carry a
            // credential in a form no check can enumerate: on a connection
            // that authenticates, the version is the content digest instead.
            if matches!(connection.auth, ConnectorAuth::Bearer { .. }) {
                body.etag = None;
            }
            Ok(match document(body, budget) {
                Ok(document) => Attempt::Fetched(document),
                Err(issue) => Attempt::Failed(issue),
            })
        }
    }
}

/// The connections a member of the topic may fetch from: only those with at
/// least one active scope grant of this topic, each with the address
/// prefixes (`{origin}{path_prefix}`) the connection's configuration and
/// the grants both allow. A non-member and a missing topic are the same
/// `not found`.
pub async fn online_sources(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    topic_id: Uuid,
) -> Result<OnlineSourcesWire, WorkbenchError> {
    super::observe::command(SERVICE, SOURCES, topic_id, async {
        let principal_id = person(principal)?;
        authorize(ports, principal_id, topic_id).await?;
        let loaded = scopes(ports, topic_id).await?;
        // A member removed while the bodies were read gets nothing.
        authorize(ports, principal_id, topic_id).await?;
        let permitted = loaded.permitted();
        let sources = ports
            .fetch
            .config()
            .web_connections()
            .filter_map(|connection| {
                let origins = connection.origin_texts();
                let allowed_prefixes: Vec<String> = permitted
                    .grants(&connection.id)
                    .iter()
                    .filter(|(_, scope)| origins.iter().any(|origin| origin == scope.origin()))
                    .map(|(_, scope)| format!("{}{}", scope.origin(), scope.path_prefix()))
                    .collect();
                (!allowed_prefixes.is_empty()).then(|| OnlineSourceWire {
                    connection: connection.id.clone(),
                    label: connection.label.clone(),
                    boundary: connection.boundary.describe().into(),
                    allowed_prefixes,
                })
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
        let principal_id = person(principal)?;
        let connection_id = chosen(&request.connection)?;
        precheck(&request.address)?;
        let normalized = normalize_address(&request.address).map_err(refused)?;
        authorize(ports, principal_id, topic_id).await?;
        let loaded = scopes(ports, topic_id).await?;
        let permitted = loaded.permitted();
        let (connection, address) = admitted(ports.fetch, connection_id, normalized)?;
        // The scope decision comes before admission, credentials and any
        // request; outside the grants is the same refusal as outside the
        // configuration.
        permitted
            .permits(&connection.id, &address)
            .ok_or_else(not_allowed)?;
        let attempted = attempt(ports, principal_id, connection, &address, &permitted).await?;
        // A scope granted or revoked meanwhile is judged again: what was
        // fetched is dropped unless it is still inside the grants. The hops
        // of a redirect are not carried back, so a document that came from
        // another address than the one requested cannot be shown to have
        // stayed inside them: it is dropped too.
        let moved = ports
            .ledger
            .load_events_from(connector_scope_stream_id(topic_id), loaded.version)
            .await?;
        if !moved.is_empty() {
            let redirected =
                matches!(&attempted, Attempt::Fetched(found) if found.final_address != address.display());
            let now = scopes(ports, topic_id).await?.permitted();
            if redirected || now.permits(&connection.id, &address).is_none() {
                return Err(not_allowed());
            }
        }
        // Last: a member removed during the fetch or the reload must not
        // receive what it fetched (nothing of it, fetched or unconfirmed).
        authorize(ports, principal_id, topic_id).await?;
        let preview = match attempted {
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

/// `ETag`, `content digest` or `Git commit`, as the preview and S-05 name the
/// version kind.
pub fn version_kind_label(version: crate::ConnectorVersion) -> &'static str {
    match version {
        crate::ConnectorVersion::ETag => "ETag",
        crate::ConnectorVersion::ContentDigest => "content digest",
        crate::ConnectorVersion::GitCommit => "Git commit",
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

/// The closed reason a refusal names for a failed fetch.
fn issue_wire(issue: ConnectorIssue) -> ConnectorIssueWire {
    match issue {
        ConnectorIssue::TimedOut => ConnectorIssueWire::TimedOut,
        ConnectorIssue::TooLarge => ConnectorIssueWire::TooLarge,
        ConnectorIssue::UnsupportedFormat => ConnectorIssueWire::UnsupportedFormat,
        ConnectorIssue::AccessDenied => ConnectorIssueWire::AccessDenied,
        ConnectorIssue::NotFound => ConnectorIssueWire::NotFound,
        ConnectorIssue::ProviderError => ConnectorIssueWire::ProviderError,
        ConnectorIssue::RateLimited => ConnectorIssueWire::RateLimited,
        ConnectorIssue::InvalidResponse => ConnectorIssueWire::InvalidResponse,
        ConnectorIssue::ConnectionNotConfigured => ConnectorIssueWire::ConnectionNotConfigured,
        ConnectorIssue::CredentialsMissing => ConnectorIssueWire::CredentialsMissing,
        ConnectorIssue::NotAFile => ConnectorIssueWire::NotAFile,
        ConnectorIssue::LfsPointer => ConnectorIssueWire::LfsPointer,
        ConnectorIssue::DirectConversation => ConnectorIssueWire::DirectConversation,
    }
}

async fn register_inner(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: OnlineMaterialRegisterWire,
) -> Result<(OnlineMaterialReceiptWire, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    let connection_id = chosen(&request.connection)?;
    precheck(&request.address)?;
    let title = raw_line(
        &request.title,
        ONLINE_TITLE_MAX_CHARS,
        RefusalFieldWire::MaterialTitle,
    )?;
    let expectation = match &request.expectation {
        OnlineExpectationWire::Fetched { sha256 } => Expectation::Fetched(
            ContentDigest::parse(sha256)
                .map_err(|_| WorkbenchError::Invalid(MessageCodeWire::OnlinePreviewFirst))?,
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
    // The scope decision: after replay, before admission, credentials and
    // any request. The commit expects the scope stream at this version, so a
    // grant or revocation in between is a `Conflict` with nothing written.
    let loaded = scopes(ports, topic_id).await?;
    let permitted = loaded.permitted();
    let (connection, address) = admitted(ports.fetch, connection_id, normalized)?;
    let grant = permitted
        .permits(&connection.id, &address)
        .ok_or_else(not_allowed)?;
    let attempted = attempt(ports, principal_id, connection, &address, &permitted).await?;
    let collected_at_micros = ports.clock.now_micros();
    let mut writes = Vec::with_capacity(5);
    let title = content(&mut writes, ports.ids, title.to_owned());
    let (body, source_revision, version, format, body_sha256, issue) =
        match (expectation, attempted) {
            (Expectation::Fetched(previewed), Attempt::Fetched(document)) => {
                if document.sha256 != previewed {
                    return Err(WorkbenchError::Invalid(MessageCodeWire::OnlineChanged));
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
                return Err(WorkbenchError::Invalid(
                    MessageCodeWire::OnlineRefetchFailed {
                        issue: issue_wire(issue),
                    },
                ));
            }
            (Expectation::Unconfirmed, Attempt::Fetched(_)) => {
                return Err(WorkbenchError::Invalid(MessageCodeWire::OnlineNowFetchable));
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
                revision: None,
                grant: Some(grant),
                git: None,
                conversation: None,
            }),
        },
    )
    .map_err(domain_error)?;
    let event = DomainEvent::MaterialRegistered(event);
    let receipt = commit_registration(
        ports,
        Registration {
            principal,
            key,
            digest,
            topic_id,
            topic_version: snapshot.access.facts.version,
            scope_version: loaded.version,
            material_id,
            event,
            writes,
        },
    )
    .await?;
    Ok((receipt, false))
}

/// What one registration commits.
struct Registration<'a> {
    principal: &'a Principal,
    key: IdempotencyKey,
    digest: [u8; 32],
    topic_id: Uuid,
    topic_version: u64,
    /// The scope stream's version the decision read.
    scope_version: u64,
    material_id: Uuid,
    event: DomainEvent,
    writes: Vec<ContentWrite>,
}

/// The one atomic commit of a registration: the topic and scope streams at
/// the versions the decision read and the new material stream.
async fn commit_registration(
    ports: &ConnectorPorts<'_>,
    registration: Registration<'_>,
) -> Result<OnlineMaterialReceiptWire, WorkbenchError> {
    let Registration {
        principal,
        key,
        digest,
        topic_id,
        topic_version,
        scope_version,
        material_id,
        event,
        writes,
    } = registration;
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
                    version: topic_version,
                },
                ExpectedStreamVersion {
                    stream_id: connector_scope_stream_id(topic_id),
                    version: scope_version,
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
    receipt(&committed.result_bytes, committed.cursor_tokens)
}

fn unconfirmed_import(issue: ConnectorIssue) -> ImportOnlineMaterialAgainWire {
    ImportOnlineMaterialAgainWire {
        outcome: ImportOnlineOutcomeWire::Unconfirmed,
        version: None,
        reason: Some(issue.describe().into()),
        cursor: None,
    }
}

fn material_unavailable() -> WorkbenchError {
    WorkbenchError::Invalid(MessageCodeWire::OnlineMaterialUnavailable)
}

fn import_receipt(
    result: &[u8],
    cursors: Vec<String>,
) -> Result<ImportOnlineMaterialAgainWire, WorkbenchError> {
    let mut answer: ImportOnlineMaterialAgainWire =
        serde_json::from_slice(result).map_err(|_| WorkbenchError::Unavailable)?;
    answer.cursor = Some(
        cursors
            .into_iter()
            .last()
            .ok_or(WorkbenchError::Unavailable)?,
    );
    Ok(answer)
}

/// Imports an unconfirmed online material again from its recorded address.
/// Only a successful fetch changes anything (a new version of the same
/// material); a failure answers `unconfirmed` with a closed reason and writes
/// nothing.
pub async fn import_online_material_again(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: ImportOnlineMaterialAgainRequestWire,
) -> Result<ImportOnlineMaterialAgainWire, WorkbenchError> {
    let topic_id = request.topic_id;
    super::observe::command(
        SERVICE,
        IMPORT_AGAIN,
        topic_id,
        import_again_inner(ports, principal, request),
    )
    .await
}

/// Order: person, raw validation, idempotency key and digest, command guard
/// and one member snapshot (`not found` for a non-member), idempotent replay
/// (after that authorization, with no fetch), then the material's own
/// refusals, the stored address, the connection and policy check, admission,
/// the fetch and one atomic commit through the workbench's material-revision
/// path.
async fn import_again_inner(
    ports: &ConnectorPorts<'_>,
    principal: &Principal,
    request: ImportOnlineMaterialAgainRequestWire,
) -> Result<(ImportOnlineMaterialAgainWire, bool), WorkbenchError> {
    let principal_id = person(principal)?;
    if request.expected_version == 0 {
        return Err(material_unavailable());
    }
    let topic_id = request.topic_id;
    let material_id = request.material_id;
    let key = topic_command_key(principal_id, IMPORT_AGAIN, topic_id, request.command_id);
    let digest = import_again_digest(topic_id, material_id, request.expected_version);
    let (_guard, snapshot) =
        member_snapshot(ports.commit, ports.reads, &key, topic_id, principal_id).await?;
    if let Some(stored) = ports.commit.lookup_idempotent(&key, digest).await? {
        return Ok((
            import_receipt(&stored.result_bytes, stored.cursor_tokens)?,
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
        return Err(WorkbenchError::Invalid(
            MessageCodeWire::OnlineNotRegistrant,
        ));
    }
    if material.malformed() {
        return Err(WorkbenchError::Unavailable);
    }
    if material.withdrawal.is_some() {
        return Err(domain_error(ideapot_domain::source::SourceError::Withdrawn));
    }
    // A requested deletion stops every new copy, before any scope, address or
    // fetch is read.
    if material.text_blocked() {
        return Err(material_unavailable());
    }
    // One scope read decides both whether this material may be imported again
    // and whether its address may be fetched: a contradictory or corrupt
    // stream is `Unavailable` before any refusal of the material.
    let loaded = scopes(ports, topic_id).await?;
    let permitted = loaded.permitted();
    if registration.connector.is_some()
        && material.current_connector().is_none_or(|source| {
            source
                .grant
                .is_none_or(|grant| !loaded.state.same_scope_is_active(&source.connection, grant))
        })
    {
        return Err(WorkbenchError::Invalid(MessageCodeWire::OnlineScopeRevoked));
    }
    let Some(current) = material
        .current_connector()
        .filter(|source| source.issue.is_some())
    else {
        return Err(WorkbenchError::Invalid(
            MessageCodeWire::OnlineNotUnconfirmed,
        ));
    };
    if material.version != request.expected_version {
        return Err(WorkbenchError::Conflict);
    }
    let context = ImportContext {
        ports,
        principal,
        principal_id,
        topic_id,
        material_id,
        expected_version: request.expected_version,
        key,
        digest,
        snapshot: &snapshot,
        fold: &fold,
        audience: registration.audience,
        scope_version: loaded.version,
    };
    if current.kind == ConnectorKind::Slack {
        return conversation::import_again(
            context,
            current,
            &PermittedChannelScopes::from_loaded(&loaded),
        )
        .await
        .map(|answer| (answer, false));
    }
    if current.kind == ConnectorKind::Git {
        return git::import_again(
            context,
            registration.original_location.as_ref(),
            current,
            &PermittedGitScopes::from_loaded(&loaded),
        )
        .await
        .map(|answer| (answer, false));
    }
    let address_text = match &registration.original_location {
        Some(location) => ports.content.get(location).await?,
        None => None,
    }
    .ok_or(WorkbenchError::Unavailable)?;
    let Some(connection) = ports.fetch.config().web(&current.connection) else {
        return Ok((
            unconfirmed_import(ConnectorIssue::ConnectionNotConfigured),
            false,
        ));
    };
    let normalized = normalize_address(&address_text).map_err(|_| WorkbenchError::Unavailable)?;
    let address = admit(connection, normalized).map_err(refused)?;
    let grant = permitted
        .permits(&connection.id, &address)
        .ok_or_else(not_allowed)?;
    let fetched = match attempt(ports, principal_id, connection, &address, &permitted).await? {
        Attempt::Failed(issue) => return Ok((unconfirmed_import(issue), false)),
        Attempt::Fetched(fetched) => fetched,
    };
    let collected_at_micros = ports.clock.now_micros();
    let mut writes = Vec::with_capacity(4);
    let body = content(&mut writes, ports.ids, fetched.text);
    let marker = content(&mut writes, ports.ids, fetched.revision);
    let reason = content(
        &mut writes,
        ports.ids,
        ONLINE_IMPORT_AGAIN_REASON.to_owned(),
    );
    let provider = content(&mut writes, ports.ids, connection.label.clone());
    let connector = ConnectorSource {
        kind: ConnectorKind::Web,
        connection: connection.id.clone(),
        provider,
        boundary: connection.boundary,
        collected_at_micros,
        version: Some(fetched.version),
        format: Some(fetched.format),
        body_sha256: Some(fetched.sha256),
        issue: None,
        revision: Some(marker),
        grant: Some(grant),
        git: None,
        conversation: None,
    };
    let answer = revise_imported(context, writes, body, reason, connector).await?;
    Ok((answer, false))
}

/// What an import again has decided before it fetches: what its one commit
/// needs, whichever connector kind the material has.
struct ImportContext<'a, 'p> {
    ports: &'a ConnectorPorts<'p>,
    principal: &'a Principal,
    principal_id: Uuid,
    topic_id: Uuid,
    material_id: Uuid,
    expected_version: u64,
    key: IdempotencyKey,
    digest: [u8; 32],
    snapshot: &'a WorkbenchSnapshot,
    fold: &'a Fold,
    audience: MaterialAudience,
    /// The scope stream's version the decision read.
    scope_version: u64,
}

/// The one atomic revision of an imported-again material: the new version's
/// body and source join the workbench's one reaction path, with the same
/// declared streams, premise graph and atomic commit as a pasted revision.
async fn revise_imported(
    context: ImportContext<'_, '_>,
    writes: Vec<ContentWrite>,
    body: ContentRef,
    reason: ContentRef,
    connector: ConnectorSource,
) -> Result<ImportOnlineMaterialAgainWire, WorkbenchError> {
    let ImportContext {
        ports,
        principal,
        principal_id,
        topic_id,
        material_id,
        expected_version,
        key,
        digest,
        snapshot,
        fold,
        audience,
        scope_version,
    } = context;
    let mut state = ideapot_domain::source::MaterialState::default();
    for recorded in snapshot
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == material_id)
    {
        ideapot_domain::source::evolve(&mut state, &recorded.event);
    }
    let revised = ideapot_domain::source::decide_revise_material(
        &state,
        ideapot_domain::source::ReviseMaterial {
            material_id,
            topic_id,
            version: expected_version,
            body,
            reason,
            revised_by: principal_id,
            attachment: None,
            connector: Some(connector),
        },
    )
    .map_err(domain_error)?;
    let new_version = revised.version;
    let result_bytes = serde_json::to_vec(&ImportOnlineMaterialAgainWire {
        outcome: ImportOnlineOutcomeWire::Imported,
        version: Some(new_version),
        reason: None,
        cursor: None,
    })
    .map_err(|_| WorkbenchError::Unavailable)?;
    let mut topic_state = ideapot_domain::topic::TopicWorkbenchState::default();
    for recorded in snapshot
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == topic_id)
    {
        ideapot_domain::topic::evolve_workbench(&mut topic_state, &recorded.event);
    }
    let event = DomainEvent::MaterialRevised(revised);
    if !conversation::conversation_events_only(std::slice::from_ref(&event)) {
        return Err(WorkbenchError::Unavailable);
    }
    let premise_graph = super::premise::premise_graph(snapshot);
    let premise_claims = premise_graph.target_claims();
    let expected = BTreeMap::from([
        (topic_id, snapshot.access.facts.version),
        (connector_scope_stream_id(topic_id), scope_version),
        (
            material_id,
            fold.versions.get(&material_id).copied().unwrap_or_default(),
        ),
    ]);
    let receipt = Box::pin(commit_workbench_batch(WorkbenchBatch {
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
        premise_source: Some(super::premise::PremiseSource::Material {
            material_id,
            audience,
        }),
        target_id: material_id,
        event,
        result_bytes: Some(result_bytes),
    }))
    .await?;
    import_receipt(&receipt.result_bytes, receipt.cursor_tokens)
}
