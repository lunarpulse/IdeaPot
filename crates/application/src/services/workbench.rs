// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-02 orchestration: reference-only decisions, atomic commands, authorized read models.
use crate::{
    AccessReadPort, AccessService, AiSessionReadPort, AttachmentWrite, BlobKey, BlobRef,
    BlobStoreError, BlobStorePort, ClaimRecorded, ClaimRelated, ClockPort, CommitBatch, CommitPort,
    ConnectorSource, ContentRef, ContentStorePort, ContentWrite, ContributionForm, DomainEvent,
    EpistemicState, ExpectedStreamVersion, ExtractionOutcome, ExtractionPort, ExtractionState,
    IdPort, IdempotencyKey, IdempotencyRecord, InputChannel, MaterialAttachment, MaterialAudience,
    MaterialCitation, MaterialRegistered, OfflineKind, OfflineRecord, PortError, Principal,
    RecordedDomainEvent, RelationKind, ReservationState, Uuid, WorkbenchReadPort,
    WorkbenchSnapshot,
};
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use ideapot_wire::workbench::*;
use std::{
    collections::{BTreeMap, BTreeSet},
    future::Future,
    pin::Pin,
    sync::Arc,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum WorkbenchError {
    NotFound,
    Conflict,
    Unavailable,
    Invalid(String),
}
impl core::fmt::Display for WorkbenchError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(match self {
            Self::NotFound => "not found",
            Self::Conflict => "Context changed since you loaded it; reload to compare",
            Self::Unavailable => "Topic workbench unavailable",
            Self::Invalid(reason) => reason.as_str(),
        })
    }
}
impl std::error::Error for WorkbenchError {}
impl From<PortError> for WorkbenchError {
    fn from(error: PortError) -> Self {
        match error {
            PortError::NotFound | PortError::Denied => Self::NotFound,
            PortError::Conflict => Self::Conflict,
            PortError::Unavailable(_) => Self::Unavailable,
        }
    }
}

fn statement_kind(
    kind: ideapot_domain::client_relay::ClientStatementKind,
) -> (ideapot_wire::ClientStatementKindWire, Option<u64>) {
    use ideapot_domain::client_relay::ClientStatementKind;
    use ideapot_wire::ClientStatementKindWire;
    match kind {
        ClientStatementKind::Answer { question } => {
            (ClientStatementKindWire::Answer, Some(question))
        }
        ClientStatementKind::Opinion => (ClientStatementKindWire::Opinion, None),
    }
}

/// Resolves the client statements a claim cites on the command's snapshot. A
/// claim that cites any also declares the topic's relay stream at that
/// snapshot's version, so a correction or a later statement committed after
/// the citations were judged conflicts the claim (and a correction judged
/// before the claim is never taken as uncited). No citations declare nothing.
fn resolve_client_citations(
    snapshot: &WorkbenchSnapshot,
    topic_id: Uuid,
    citations: &[ClientStatementCitationWire],
    expected: &mut BTreeMap<Uuid, u64>,
) -> Result<Vec<ideapot_domain::claim::ClientStatementCitation>, WorkbenchError> {
    if citations.is_empty() {
        return Ok(Vec::new());
    }
    let relay = super::client_relay::fold_client_relay(snapshot)?;
    let requested: Vec<_> = citations
        .iter()
        .map(|citation| ideapot_domain::client_relay::StatementCite {
            statement: citation.statement,
            version: citation.version,
        })
        .collect();
    let cited = ideapot_domain::client_relay::cite_statements(&relay, topic_id, &requested)
        .map_err(super::client_relay::relay_error)?;
    expected.insert(
        ideapot_domain::client_relay::client_relay_stream_id(topic_id),
        relay.version,
    );
    Ok(cited)
}

#[derive(Clone)]
pub(crate) struct ChangeRefs {
    reason: ContentRef,
    pub(crate) by: Uuid,
    pub(crate) at: i64,
    /// The ledger event that recorded the change, for consumers that key a
    /// transition on it.
    pub(crate) event_id: Uuid,
}
/// One revision of the topic profile, by reference.
#[derive(Clone)]
struct ProfileRevisionRefs {
    requirements: ContentRef,
    constraints: ContentRef,
    desired_outputs: ContentRef,
    product_owner: Uuid,
    reason: ContentRef,
    by: Uuid,
    at: i64,
}
#[derive(Clone)]
struct InvariantHistoryRefs {
    version: u64,
    statement: ContentRef,
    source: ContentRef,
    applicability: ContentRef,
    reason: Option<ContentRef>,
    by: Uuid,
    at: i64,
}
#[derive(Clone)]
pub(crate) struct InvariantRefs {
    pub(crate) version: u64,
    pub(crate) statement: ContentRef,
    pub(crate) source: ContentRef,
    pub(crate) applicability: ContentRef,
    latest_change: Option<ChangeRefs>,
    history: Vec<InvariantHistoryRefs>,
}
#[derive(Clone)]
struct ReviewRefs {
    previous: Option<EpistemicState>,
    state: EpistemicState,
    reviewer: Uuid,
    at: i64,
    result: Option<ContentRef>,
    condition: Option<ContentRef>,
}
pub(crate) struct ClaimRefs {
    pub(crate) current: ClaimRecorded,
    pub(crate) version: u64,
    reviews: Vec<ReviewRefs>,
}
impl ClaimRefs {
    /// The epistemic state and condition the claim had at review version
    /// `version` (1 when recorded, plus 1 per review), read back from its own
    /// history; `None` for a version it never had.
    pub(crate) fn at_version(&self, version: u64) -> Option<(EpistemicState, Option<&ContentRef>)> {
        let review = self
            .reviews
            .get(usize::try_from(version.checked_sub(1)?).ok()?)?;
        Some((review.state, review.condition.as_ref()))
    }
}

/// Viewer-scoped objection facts for downstream consumers (including story 3.12).
/// Protected citation identities are removed rather than replaced by placeholders.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectionReadModel {
    pub objection_id: Uuid,
    pub claim_id: Uuid,
    pub claim_version: u64,
    pub version: u64,
    pub status: ideapot_domain::claim::ObjectionStatus,
    pub reason: ContentRef,
    pub raised_by: Uuid,
    pub raised_at_micros: i64,
    pub raised_event_id: Uuid,
    pub cited_evidence: Option<MaterialCitation>,
    pub inaccessible_evidence_count: u32,
    pub positions: Vec<ObjectionPositionReadModel>,
    pub resolutions: Vec<ObjectionResolutionReadModel>,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectionPositionReadModel {
    pub member: Uuid,
    pub known_reason: Option<ContentRef>,
    pub recorded_at_micros: i64,
    pub event_id: Uuid,
}
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ObjectionResolutionReadModel {
    pub status: ideapot_domain::claim::ObjectionStatus,
    pub resolved_by: Uuid,
    pub known_reason: Option<ContentRef>,
    pub review_event_id: Option<Uuid>,
    pub recorded_at_micros: i64,
    pub event_id: Uuid,
}
pub(crate) struct MaterialVersionRefs {
    pub(crate) version: u64,
    pub(crate) body: ContentRef,
    pub(crate) reason: Option<ContentRef>,
    pub(crate) by: Uuid,
    pub(crate) at: i64,
    /// The event that recorded this version (the registration or the
    /// revision).
    pub(crate) event_id: Uuid,
    /// This version's binary original; `None` for Markdown.
    pub(crate) attachment: Option<MaterialAttachment>,
    /// The offline record of the registered version; a corrected version
    /// carries none (the registration's record applies to every version).
    pub(crate) offline: Option<OfflineRecord>,
    /// The online source of the only version an online material has.
    pub(crate) connector: Option<ConnectorSource>,
}
/// A restoration that closed the registrant's own access loss.
#[derive(Clone)]
pub(crate) struct RestorationRefs {
    pub(crate) by: Uuid,
    pub(crate) at: i64,
}
/// A state-beginning event with its recording time, so a consumer that keys
/// and dates an item on it needs no search of the ledger.
#[derive(Clone, Copy)]
pub(crate) struct Transition {
    pub(crate) event_id: Uuid,
    pub(crate) at: i64,
}
/// The stored text that marks where an online version came from and what it
/// covers: the version marker, a Git reference's name, a conversation's scope
/// and its label. The connection's own label is not among them.
pub(crate) fn connector_marks(source: &ConnectorSource) -> impl Iterator<Item = &ContentRef> {
    source
        .revision
        .iter()
        .chain(source.git.iter().filter_map(|git| match &git.reference {
            ideapot_domain::source::GitReference::Branch(name)
            | ideapot_domain::source::GitReference::Tag(name) => Some(name),
            ideapot_domain::source::GitReference::Commit(_) => None,
        }))
        .chain(
            source
                .conversation
                .iter()
                .flat_map(|conversation| [&conversation.scope, &conversation.label]),
        )
}
/// One observation of the online source, adopted or not. Each stored body is
/// a copy that outlives the observation being replaced or cleared, so a
/// deletion request lists every one.
#[derive(Clone)]
pub(crate) struct ObservationRefs {
    pub(crate) compared_version: u64,
    pub(crate) body: ContentRef,
    pub(crate) connector: ConnectorSource,
}
/// The latest observed state of the online source that differs from the
/// current version.
#[derive(Clone)]
pub(crate) struct PendingUpstream {
    pub(crate) compared_version: u64,
    pub(crate) body: ContentRef,
    pub(crate) connector: ConnectorSource,
    /// The observation that first showed this text; later observations of
    /// the same text keep it.
    pub(crate) event_id: Uuid,
    pub(crate) at: i64,
}
/// The first request to delete a material's original text.
#[derive(Clone)]
pub(crate) struct DeletionRefs {
    /// The first command's identity: the cause the recovery effect names and
    /// the key its receipt was stored under.
    pub(crate) command_id: Uuid,
    /// The account that sent the first command.
    pub(crate) actor: Option<Uuid>,
    /// Whether a recovery replay wrote the request (header actor: the
    /// replay's system actor). Then `command_id` is the cause event id, and
    /// the receipt is the replay's own idempotency record.
    pub(crate) replayed: bool,
    /// The request event itself: the cause a removal target names.
    pub(crate) event_id: Uuid,
    /// The material version the request named.
    pub(crate) material_version: u64,
}
pub(crate) struct MaterialRefs {
    pub(crate) registration: MaterialRegistered,
    pub(crate) body: ContentRef,
    pub(crate) version: u64,
    pub(crate) registered_at: i64,
    pub(crate) history: Vec<MaterialVersionRefs>,
    pub(crate) withdrawal: Option<ChangeRefs>,
    pub(crate) access_losses: Vec<ChangeRefs>,
    /// Restorations that closed the registrant's own access loss, in order.
    pub(crate) access_restorations: Vec<RestorationRefs>,
    /// The latest observation of a newer online document that has not been
    /// adopted. Registrant-only content: it never decides availability,
    /// exclusion or citability, and is replaced or cleared by later facts.
    pub(crate) pending_upstream: Option<PendingUpstream>,
    /// Every observation of the online source recorded in the material's own
    /// stream, in order, whether or not it was adopted, replaced or cleared.
    /// Unlike `pending_upstream` it never forgets one: each holds a stored
    /// body.
    pub(crate) observations: Vec<ObservationRefs>,
    /// Whether the Git document's reviewed commit was last seen on the
    /// tracked branch. Registrant-only status that never decides
    /// availability, exclusion or citability.
    pub(crate) known_reviewed: crate::ReviewedAtSource,
    /// An observation or restoration that contradicts the registration or
    /// the version it names (a non-online material, another connection, a
    /// stale compared version, a restorer who is not the registrant): corrupt
    /// like a contradicting revision.
    pub(crate) refresh_contradicts_source: bool,
    /// A revision whose online source contradicts the registration (an
    /// online material revised without its source, any other material
    /// revised with one, or another kind, connection or an unfetched
    /// source): corrupt, so the material is excluded and its reads fail.
    pub(crate) revision_contradicts_source: bool,
    /// An online material whose current version's grant is no longer active
    /// for this topic (or that has none): excluded like any unavailable
    /// material, with its recorded versions and citations untouched.
    pub(crate) revoked_scope: bool,
    /// The revocation that made this material's scope inactive: the latest
    /// one of a grant of the same connection and scope.
    scope_revocation: Option<Transition>,
    /// The observation that started the current interval in which the
    /// reviewed commit was not on the tracked branch.
    pub(crate) reviewed_unavailable_since: Option<Transition>,
    /// The first request to delete the original text. From it on, no path
    /// reads or reuses the text of any version.
    pub(crate) deletion: Option<DeletionRefs>,
}
impl MaterialRefs {
    /// The version entry recorded as `version`.
    pub(crate) fn at_version(&self, version: u64) -> Option<&MaterialVersionRefs> {
        self.history.iter().find(|entry| entry.version == version)
    }
    /// The current version's original; `None` for Markdown.
    fn current_attachment(&self) -> Option<&MaterialAttachment> {
        self.at_version(self.version)
            .and_then(|entry| entry.attachment.as_ref())
    }
    /// AI context and shared derivatives judge the current version.
    pub(crate) fn is_unconfirmed(&self) -> bool {
        // A corrected version of an offline record carries no offline record
        // of its own; the registration's kind judges every version.
        self.at_version(self.version).is_some_and(|entry| {
            crate::version_is_unconfirmed(
                entry.attachment.as_ref(),
                self.registration.offline.as_ref(),
                entry.connector.as_ref(),
            )
        })
    }
    /// Withdrawn or its original location lost. A requested deletion is not
    /// one of these: it blocks reading and reuse (`text_blocked`) without
    /// becoming a withdrawal or an access loss anyone is told about.
    pub(crate) fn unavailable(&self) -> bool {
        self.withdrawal.is_some() || !self.access_losses.is_empty()
    }
    /// A stored online source that fails the domain's consistency check;
    /// reads and commands that touch the material are `Unavailable`.
    pub(crate) fn malformed(&self) -> bool {
        !self.registration.connector_is_consistent()
            || self.revision_contradicts_source
            || self.refresh_contradicts_source
    }
    /// The original text may not be read or reused: its deletion was
    /// requested. Visibility and the right to ask are separate questions.
    pub(crate) fn text_blocked(&self) -> bool {
        self.deletion.is_some()
    }
    /// Whether `principal` may ask to delete this text, whatever channel it
    /// came through: the registrant or a persisted administrator. Reading,
    /// withdrawing or losing access alone is not enough.
    pub(crate) fn deletion_requestable_by(
        &self,
        principal: Uuid,
        administrators: &crate::SharingAdministrators,
    ) -> bool {
        principal == self.registration.registered_by || administrators.contains(principal)
    }
    /// The current version's online source.
    pub(crate) fn current_connector(&self) -> Option<&ConnectorSource> {
        self.at_version(self.version)
            .and_then(|entry| entry.connector.as_ref())
    }
    /// The marker text of the current version's source. A viewer other than
    /// the registrant gets it only when it is a real ETag; a marker derived
    /// from the stored text's digest stays with the registrant.
    pub(crate) fn source_revision_ref(&self, registrant_view: bool) -> Option<&ContentRef> {
        let source = self.current_connector();
        if !registrant_view
            && source.is_some_and(|source| source.version != Some(crate::ConnectorVersion::ETag))
        {
            return None;
        }
        source
            .and_then(|source| source.revision.as_ref())
            .or(self.registration.source_revision.as_ref())
    }
    /// The connector scope this material was fetched under is revoked (or
    /// never recorded, or the topic's scope stream is contradictory).
    pub(crate) fn scope_revoked(&self) -> bool {
        self.revoked_scope
    }
    /// The transition that recorded the current version.
    pub(crate) fn current_version_transition(&self) -> Option<Transition> {
        self.at_version(self.version).map(|entry| Transition {
            event_id: entry.event_id,
            at: entry.at,
        })
    }
    /// The transition a scope revocation is told apart by: the revocation of
    /// the scope, or the current version for a material whose grant is unknown.
    pub(crate) fn scope_revocation_transition(&self) -> Option<Transition> {
        self.scope_revocation
            .or_else(|| self.current_version_transition())
    }
    /// The registrant can still import again or refresh from the source.
    pub(crate) fn source_actionable(&self) -> bool {
        self.withdrawal.is_none() && !self.scope_revoked()
    }
    /// S-05's `can_import_again`.
    pub(crate) fn can_import_again(&self, registrant_view: bool) -> bool {
        registrant_view && self.source_actionable() && self.is_unconfirmed()
    }
    /// The newer online version, which only the registrant is shown.
    pub(crate) fn newer_upstream(&self, registrant_view: bool) -> Option<&PendingUpstream> {
        self.pending_upstream.as_ref().filter(|_| registrant_view)
    }
    /// The registrant's own open access loss (the one a refresh recorded);
    /// another member's report is not it.
    pub(crate) fn registrant_access_loss(&self) -> Option<&ChangeRefs> {
        self.access_losses
            .iter()
            .rev()
            .find(|loss| loss.by == self.registration.registered_by)
    }
    /// Whether the reviewed commit was last seen on the tracked branch; only
    /// a confirmed branch document has one.
    pub(crate) fn reviewed_at_source(
        &self,
        git: &crate::GitSource,
    ) -> Option<crate::ReviewedAtSource> {
        (matches!(git.reference, crate::GitReference::Branch(_)) && git.pin.is_some())
            .then_some(self.known_reviewed)
    }
    /// S-05's `reviewed_at_source: Unavailable`, drawn for the registrant.
    pub(crate) fn reviewed_unavailable(&self, registrant_view: bool) -> bool {
        registrant_view
            && self
                .current_connector()
                .and_then(|source| source.git.as_ref())
                .and_then(|git| self.reviewed_at_source(git))
                == Some(crate::ReviewedAtSource::Unavailable)
    }
    pub(crate) fn excluded(&self) -> bool {
        self.unavailable()
            || self.text_blocked()
            || self.is_unconfirmed()
            || self.malformed()
            || self.scope_revoked()
    }
    /// Every AI input path (sessions, breadth and depth, assembled context)
    /// leaves out what is excluded and every online material: its fetched
    /// text never leaves the registrant (data-processing opt-in is later).
    pub(crate) fn ai_excluded(&self) -> bool {
        self.excluded() || self.registration.connector.is_some()
    }
    /// The current version's channel and status labels as S-05 shows them;
    /// shared material content carries the same ones.
    pub(crate) fn status(&self) -> Result<MaterialStatus, WorkbenchError> {
        if self.malformed() {
            return Err(WorkbenchError::Unavailable);
        }
        let current = self.current_attachment();
        let offline = self.registration.offline.as_ref();
        // An original attached to an offline record is kept as the record's
        // scan, never extracted: it has no extraction to label.
        let (extraction, extraction_reason) = if offline.is_some() {
            (None, None)
        } else {
            extraction_labels(current)
        };
        let online_kind = self
            .registration
            .connector
            .as_ref()
            .map(|source| source.kind);
        Ok(MaterialStatus {
            channel: match current.map(|a| a.channel) {
                _ if offline.is_some() => OFFLINE_CHANNEL,
                None if online_kind == Some(crate::ConnectorKind::Git) => GIT_CHANNEL,
                None if online_kind == Some(crate::ConnectorKind::Slack) => CONVERSATION_CHANNEL,
                None if online_kind.is_some() => ONLINE_CHANNEL,
                None => "Markdown",
                Some(InputChannel::Pdf) => "PDF",
                Some(InputChannel::Docx) => "DOCX",
                Some(InputChannel::Image) => "Image",
            },
            extraction,
            extraction_reason,
            unconfirmed: self.is_unconfirmed(),
            offline: offline.map(|record| OfflineStatus {
                kind: offline_kind_label(record.kind),
                status: offline_status_label(record.kind),
                participation_context: record.participation_context.clone(),
            }),
        })
    }
}
/// [`MaterialRefs::status`]; the participation context is still a reference.
pub(crate) struct MaterialStatus {
    pub(crate) channel: &'static str,
    pub(crate) extraction: Option<String>,
    pub(crate) extraction_reason: Option<String>,
    pub(crate) unconfirmed: bool,
    pub(crate) offline: Option<OfflineStatus>,
}
pub(crate) struct OfflineStatus {
    pub(crate) kind: &'static str,
    pub(crate) status: Option<&'static str>,
    pub(crate) participation_context: ContentRef,
}
pub(crate) struct Fold {
    title: Option<ContentRef>,
    purpose: Option<ContentRef>,
    purpose_change: Option<ChangeRefs>,
    /// The opening owner, the product owner until a revision names another.
    opening_owner: Option<Uuid>,
    /// Profile revisions, oldest first; the profile version is their count.
    profile_history: Vec<ProfileRevisionRefs>,
    pub(crate) invariants: BTreeMap<Uuid, InvariantRefs>,
    pub(crate) materials: BTreeMap<Uuid, MaterialRefs>,
    pub(crate) claims: BTreeMap<Uuid, ClaimRefs>,
    pub(crate) relations: Vec<ClaimRelated>,
    pub(crate) related: BTreeMap<Uuid, ContentRef>,
    pub(crate) versions: BTreeMap<Uuid, u64>,
}
impl Fold {
    /// The topic's opening title reference.
    pub(crate) fn title_ref(&self) -> Option<&ContentRef> {
        self.title.as_ref()
    }
    /// The topic's current purpose reference (the latest revision).
    pub(crate) fn purpose_ref(&self) -> Option<&ContentRef> {
        self.purpose.as_ref()
    }
    pub(crate) fn from_snapshot(snapshot: &WorkbenchSnapshot) -> Self {
        let mut fold = Self {
            title: None,
            purpose: None,
            purpose_change: None,
            opening_owner: None,
            profile_history: Vec::new(),
            invariants: BTreeMap::new(),
            materials: BTreeMap::new(),
            claims: BTreeMap::new(),
            relations: Vec::new(),
            related: BTreeMap::new(),
            versions: BTreeMap::new(),
        };
        let mut scope =
            ideapot_domain::connector::ConnectorScopeState::new(snapshot.access.facts.topic_id);
        let mut scope_contradicted = false;
        // The grants and revocations the scope stream made, so a material can
        // name the revocation that closed its scope.
        let mut grants = BTreeMap::new();
        let mut latest_revocation = BTreeMap::new();
        for recorded in &snapshot.events {
            *fold.versions.entry(recorded.header.stream_id).or_default() += 1;
            match &recorded.event {
                DomainEvent::TopicOpened(e) => {
                    fold.title = Some(e.title.clone());
                    fold.purpose = Some(e.purpose.clone());
                    fold.opening_owner = Some(e.owner_id);
                }
                DomainEvent::TopicProfileRevised(e) => {
                    fold.profile_history.push(ProfileRevisionRefs {
                        requirements: e.requirements.clone(),
                        constraints: e.constraints.clone(),
                        desired_outputs: e.desired_outputs.clone(),
                        product_owner: e.product_owner,
                        reason: e.reason.clone(),
                        by: e.revised_by,
                        at: recorded.header.recorded_at,
                    });
                }
                DomainEvent::TopicPurposeRevised(e) => {
                    fold.purpose = Some(e.purpose.clone());
                    fold.purpose_change = Some(ChangeRefs {
                        reason: e.reason.clone(),
                        by: e.revised_by,
                        at: recorded.header.recorded_at,
                        event_id: recorded.header.event_id,
                    });
                }
                DomainEvent::TopicInvariantProposed(e) => {
                    fold.invariants.insert(
                        e.invariant_id,
                        InvariantRefs {
                            version: 1,
                            statement: e.statement.clone(),
                            source: e.source.clone(),
                            applicability: e.applicability.clone(),
                            latest_change: None,
                            history: vec![InvariantHistoryRefs {
                                version: 1,
                                statement: e.statement.clone(),
                                source: e.source.clone(),
                                applicability: e.applicability.clone(),
                                reason: None,
                                by: e.proposed_by,
                                at: recorded.header.recorded_at,
                            }],
                        },
                    );
                }
                DomainEvent::TopicInvariantRevised(e) => {
                    if let Some(invariant) = fold.invariants.get_mut(&e.invariant_id) {
                        invariant.version += 1;
                        invariant.statement = e.statement.clone();
                        invariant.source = e.source.clone();
                        invariant.applicability = e.applicability.clone();
                        invariant.latest_change = Some(ChangeRefs {
                            reason: e.reason.clone(),
                            by: e.revised_by,
                            at: recorded.header.recorded_at,
                            event_id: recorded.header.event_id,
                        });
                        invariant.history.push(InvariantHistoryRefs {
                            version: invariant.version,
                            statement: e.statement.clone(),
                            source: e.source.clone(),
                            applicability: e.applicability.clone(),
                            reason: Some(e.reason.clone()),
                            by: e.revised_by,
                            at: recorded.header.recorded_at,
                        });
                    }
                }
                DomainEvent::TopicMemberRelated(e) => {
                    fold.related.insert(e.member_id, e.reason.clone());
                }
                DomainEvent::TopicMemberRemoved(e) => {
                    fold.related.remove(&e.member_id);
                }
                DomainEvent::MaterialRegistered(e) => {
                    fold.materials.insert(
                        e.material_id,
                        MaterialRefs {
                            registration: e.clone(),
                            body: e.body.clone(),
                            version: 1,
                            registered_at: recorded.header.recorded_at,
                            withdrawal: None,
                            revision_contradicts_source: false,
                            refresh_contradicts_source: false,
                            revoked_scope: false,
                            scope_revocation: None,
                            reviewed_unavailable_since: None,
                            deletion: None,
                            access_losses: Vec::new(),
                            access_restorations: Vec::new(),
                            pending_upstream: None,
                            observations: Vec::new(),
                            known_reviewed: crate::ReviewedAtSource::Reachable,
                            history: vec![MaterialVersionRefs {
                                version: 1,
                                body: e.body.clone(),
                                reason: None,
                                by: e.registered_by,
                                at: recorded.header.recorded_at,
                                event_id: recorded.header.event_id,
                                attachment: e.attachment.clone(),
                                offline: e.offline.clone(),
                                connector: e.connector.clone(),
                            }],
                        },
                    );
                }
                DomainEvent::MaterialRevised(e) => {
                    if let Some(material) = fold.materials.get_mut(&e.material_id) {
                        material.revision_contradicts_source |=
                            !match (&material.registration.connector, &e.connector) {
                                (None, None) => true,
                                (Some(registered), Some(revised)) => {
                                    e.connector_is_consistent()
                                        && revised.keeps_registration_of(registered)
                                }
                                _ => false,
                            };
                        material.body = e.body.clone();
                        material.pending_upstream = None;
                        material.known_reviewed = crate::ReviewedAtSource::Reachable;
                        material.reviewed_unavailable_since = None;
                        material.version = e.version;
                        material.history.push(MaterialVersionRefs {
                            version: e.version,
                            body: e.body.clone(),
                            reason: Some(e.reason.clone()),
                            by: e.revised_by,
                            at: recorded.header.recorded_at,
                            event_id: recorded.header.event_id,
                            attachment: e.attachment.clone(),
                            offline: None,
                            connector: e.connector.clone(),
                        });
                    }
                }
                DomainEvent::MaterialWithdrawn(e) => {
                    if let Some(material) = fold.materials.get_mut(&e.material_id) {
                        material.withdrawal = Some(ChangeRefs {
                            reason: e.reason.clone(),
                            by: e.withdrawn_by,
                            at: recorded.header.recorded_at,
                            event_id: recorded.header.event_id,
                        });
                    }
                }
                DomainEvent::MaterialDeletionRequested(e) => {
                    if let Some(material) = fold.materials.get_mut(&e.material_id) {
                        if recorded.header.stream_id == e.material_id
                            && e.topic_id == material.registration.topic_id
                            && material.deletion.is_none()
                        {
                            material.deletion = Some(DeletionRefs {
                                command_id: recorded.header.causation_id,
                                actor: recorded.header.actor.id.parse().ok(),
                                replayed: crate::recovery_replay::is_replay_actor(
                                    &recorded.header.actor,
                                ),
                                event_id: recorded.header.event_id,
                                material_version: e.material_version,
                            });
                        }
                    }
                }
                DomainEvent::MaterialAccessLost(e) => {
                    if let Some(material) = fold.materials.get_mut(&e.material_id) {
                        material.access_losses.push(ChangeRefs {
                            reason: e.reason.clone(),
                            by: e.reported_by,
                            at: recorded.header.recorded_at,
                            event_id: recorded.header.event_id,
                        });
                    }
                }
                DomainEvent::MaterialAccessRestored(e) => {
                    if let Some(material) = fold.materials.get_mut(&e.material_id) {
                        // A restoration closes the registrant's own open loss;
                        // one with nothing to close, another actor, another
                        // stream or topic, or no source contradicts the log.
                        if recorded.header.stream_id != e.material_id
                            || e.topic_id != material.registration.topic_id
                            || material.registration.connector.is_none()
                            || e.restored_by != material.registration.registered_by
                            || !material
                                .access_losses
                                .iter()
                                .any(|loss| loss.by == e.restored_by)
                        {
                            material.refresh_contradicts_source = true;
                        } else {
                            // Only the restorer's own loss closes; another
                            // reporter's stays open and so does a withdrawal.
                            material
                                .access_losses
                                .retain(|loss| loss.by != e.restored_by);
                            material.access_restorations.push(RestorationRefs {
                                by: e.restored_by,
                                at: recorded.header.recorded_at,
                            });
                        }
                    }
                }
                DomainEvent::MaterialUpstreamChanged(e) => {
                    if let Some(material) = fold.materials.get_mut(&e.material_id) {
                        // Every stored body is a copy whether or not the record
                        // is consistent with the material, so every observation
                        // naming it is listed, before any validity check.
                        material.observations.push(ObservationRefs {
                            compared_version: e.compared_version,
                            body: e.body.clone(),
                            connector: e.connector.clone(),
                        });
                        let consistent = e.is_intrinsically_valid()
                            && recorded.header.stream_id == e.material_id
                            && e.topic_id == material.registration.topic_id
                            && e.observed_by == material.registration.registered_by
                            && e.compared_version == material.version
                            && material
                                .registration
                                .connector
                                .as_ref()
                                .is_some_and(|source| {
                                    e.connector.kind == source.kind
                                        && e.connector.connection == source.connection
                                })
                            && material.current_connector().is_some_and(|current| {
                                current.git.as_ref().map(|git| &git.reference)
                                    == e.connector.git.as_ref().map(|git| &git.reference)
                                    && current.conversation.as_ref().map(|conversation| {
                                        (conversation.unit, &conversation.scope)
                                    }) == e.connector.conversation.as_ref().map(|conversation| {
                                        (conversation.unit, &conversation.scope)
                                    })
                            });
                        if consistent {
                            let current = material
                                .current_connector()
                                .and_then(|source| source.body_sha256);
                            let carried = material
                                .pending_upstream
                                .as_ref()
                                .filter(|pending| {
                                    pending.connector.body_sha256 == e.connector.body_sha256
                                })
                                .map(|pending| (pending.event_id, pending.at));
                            material.pending_upstream =
                                (current != e.connector.body_sha256).then(|| {
                                    let (event_id, at) = carried.unwrap_or((
                                        recorded.header.event_id,
                                        recorded.header.recorded_at,
                                    ));
                                    PendingUpstream {
                                        compared_version: e.compared_version,
                                        body: e.body.clone(),
                                        connector: e.connector.clone(),
                                        event_id,
                                        at,
                                    }
                                });
                            if let Some(reviewed) = e.reviewed_at_source {
                                match reviewed {
                                    crate::ReviewedAtSource::Unavailable
                                        if material.known_reviewed
                                            != crate::ReviewedAtSource::Unavailable =>
                                    {
                                        material.reviewed_unavailable_since = Some(Transition {
                                            event_id: recorded.header.event_id,
                                            at: recorded.header.recorded_at,
                                        });
                                    }
                                    crate::ReviewedAtSource::Reachable => {
                                        material.reviewed_unavailable_since = None;
                                    }
                                    crate::ReviewedAtSource::Unavailable => {}
                                }
                                material.known_reviewed = reviewed;
                            }
                        } else {
                            material.refresh_contradicts_source = true;
                        }
                    }
                }
                DomainEvent::ClaimRecorded(e) => {
                    fold.claims.insert(
                        e.claim_id,
                        ClaimRefs {
                            current: e.clone(),
                            version: 1,
                            reviews: vec![ReviewRefs {
                                previous: None,
                                state: e.state,
                                reviewer: e.contributor,
                                at: recorded.header.recorded_at,
                                result: e.review_result.clone(),
                                condition: e.condition.clone(),
                            }],
                        },
                    );
                }
                DomainEvent::ClaimReviewed(e) => {
                    if let Some(claim) = fold.claims.get_mut(&e.claim_id) {
                        claim.reviews.push(ReviewRefs {
                            previous: Some(claim.current.state),
                            state: e.state,
                            reviewer: e.reviewer,
                            at: recorded.header.recorded_at,
                            result: Some(e.result.clone()),
                            condition: e
                                .condition
                                .clone()
                                .or_else(|| claim.current.condition.clone()),
                        });
                        claim.version += 1;
                        if let Some(condition) = &e.condition {
                            claim.current.condition = Some(condition.clone());
                        }
                        if let Some(interprets) = &e.interprets {
                            claim.current.interprets =
                                (!interprets.is_empty()).then(|| interprets.clone());
                        }
                        claim.current.state = e.state;
                        claim.current.evidence = e.evidence.clone();
                        claim.current.review_result = Some(e.result.clone());
                    }
                }
                DomainEvent::ConnectorScope(e) => {
                    use ideapot_domain::connector::ConnectorScopeEvent as ScopeEvent;
                    if scope.apply(e).is_err() {
                        scope_contradicted = true;
                    } else {
                        match e {
                            ScopeEvent::ConnectorScopeGranted(granted) => {
                                grants.insert(
                                    granted.grant_id,
                                    (granted.connection.clone(), granted.scope_sha256),
                                );
                            }
                            ScopeEvent::ConnectorScopeRevoked(revoked) => {
                                if let Some(scope_of) = grants.get(&revoked.grant_id) {
                                    latest_revocation.insert(
                                        scope_of.clone(),
                                        Transition {
                                            event_id: recorded.header.event_id,
                                            at: recorded.header.recorded_at,
                                        },
                                    );
                                }
                            }
                        }
                    }
                }
                DomainEvent::ClaimRelated(e) => fold.relations.push(e.clone()),
                _ => {}
            }
        }
        for material in fold.materials.values_mut() {
            let online = material.registration.connector.is_some();
            let revoked = online
                && (scope_contradicted
                    || material.current_connector().is_none_or(|source| {
                        source.grant.is_none_or(|grant| {
                            !scope.same_scope_is_active(&source.connection, grant)
                        })
                    }));
            material.revoked_scope = revoked;
            material.scope_revocation = (revoked && !scope_contradicted)
                .then(|| {
                    let source = material.current_connector()?;
                    let scope_of = grants.get(&source.grant?)?;
                    if scope_of.0 != source.connection {
                        return None;
                    }
                    latest_revocation.get(scope_of).copied()
                })
                .flatten();
        }
        fold
    }
}
pub(crate) fn state_label(state: EpistemicState) -> &'static str {
    match state {
        EpistemicState::VerifiedFact => "Verified fact",
        EpistemicState::ConditionalAssumption => "Conditional assumption",
        EpistemicState::IfPremise => "If premise",
        EpistemicState::Uncertainty => "Uncertainty",
    }
}
fn form_label(form: ContributionForm) -> &'static str {
    match form {
        ContributionForm::Claim => "Claim",
        ContributionForm::Opinion => "Opinion",
        ContributionForm::Insight => "Insight",
    }
}
fn relation_label(kind: RelationKind) -> &'static str {
    match kind {
        RelationKind::DependsOn => "Depends on",
        RelationKind::Disputes => "Disputes",
    }
}
pub(crate) fn handle(snapshot: &WorkbenchSnapshot, id: Uuid) -> String {
    snapshot
        .handles
        .get(&id)
        .cloned()
        .unwrap_or_else(|| id.to_string())
}
/// Whether a Registrant-audience material is shared with someone right now
/// (a share that was not stopped): revising it, adopting a newer version and
/// the attention wording all ask this.
pub(crate) fn material_actively_shared(snapshot: &WorkbenchSnapshot, material_id: Uuid) -> bool {
    AccessService::<dyn AccessReadPort>::sharing_states(snapshot)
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
}
pub(crate) fn allowed_materials(
    principal: Uuid,
    snapshot: &WorkbenchSnapshot,
    fold: &Fold,
) -> BTreeSet<Uuid> {
    fold.materials
        .iter()
        .filter_map(|(id, material)| {
            AccessService::<dyn AccessReadPort>::material_visible(
                principal,
                snapshot,
                &material.registration,
            )
            .then_some(*id)
        })
        .collect()
}
/// Whether `principal` may read the text of `material_id` right now: the
/// material is visible to them and its deletion was not requested. Being
/// allowed to see a row is not a right to its text.
pub(crate) fn usable_material(
    principal: Uuid,
    snapshot: &WorkbenchSnapshot,
    fold: &Fold,
    material_id: Uuid,
) -> bool {
    fold.materials.get(&material_id).is_some_and(|material| {
        !material.text_blocked()
            && AccessService::<dyn AccessReadPort>::material_visible(
                principal,
                snapshot,
                &material.registration,
            )
    })
}

/// Everyone who authored at least one record the viewer can read: a claim's
/// current recording, an invariant proposal, a relation, a current material
/// registration, or an objection. Records the viewer cannot access never
/// contribute, so hidden activity cannot change the result.
pub(crate) fn visible_contributors(viewer: Uuid, snapshot: &WorkbenchSnapshot) -> BTreeSet<Uuid> {
    let fold = Fold::from_snapshot(snapshot);
    let allowed = allowed_materials(viewer, snapshot, &fold);
    let mut contributors: BTreeSet<Uuid> = fold
        .claims
        .values()
        .map(|claim| claim.current.contributor)
        .chain(
            fold.invariants
                .values()
                .filter_map(|invariant| invariant.history.first().map(|first| first.by)),
        )
        .chain(fold.relations.iter().map(|relation| relation.recorded_by))
        .collect();
    contributors.extend(
        fold.materials
            .iter()
            .filter(|(id, material)| allowed.contains(id) && !material.excluded())
            .map(|(_, material)| material.registration.registered_by),
    );
    contributors.extend(
        objection_models(snapshot, &allowed)
            .into_iter()
            .map(|objection| objection.raised_by),
    );
    contributors
}

pub struct TopicWorkbenchService {
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    clock: Arc<dyn ClockPort>,
}
impl TopicWorkbenchService {
    pub fn new(
        reads: Arc<dyn WorkbenchReadPort>,
        access: Arc<dyn AccessReadPort>,
        content: Arc<dyn ContentStorePort>,
        clock: Arc<dyn ClockPort>,
    ) -> Self {
        Self {
            reads,
            access,
            content,
            clock,
        }
    }
    async fn body(&self, reference: &ContentRef) -> Result<String, WorkbenchError> {
        self.content
            .get(reference)
            .await?
            .ok_or(WorkbenchError::Unavailable)
    }
    async fn optional_body(
        &self,
        reference: Option<&ContentRef>,
    ) -> Result<Option<String>, WorkbenchError> {
        match reference {
            Some(reference) => Ok(Some(self.body(reference).await?)),
            None => Ok(None),
        }
    }
    async fn snapshot(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<WorkbenchSnapshot, WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(principal, &snapshot.access).allowed
        {
            return Err(WorkbenchError::NotFound);
        }
        Ok(snapshot)
    }
    async fn reauthorize(
        &self,
        principal: Uuid,
        snapshot: &WorkbenchSnapshot,
    ) -> Result<(), WorkbenchError> {
        let decision = AccessService::new(self.access.clone())
            .topic_access(principal, snapshot.access.facts.topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !decision.allowed {
            return Err(WorkbenchError::NotFound);
        }
        if decision.topic_version != snapshot.access.facts.version {
            return Err(WorkbenchError::Conflict);
        }
        Ok(())
    }
    async fn material_metadata(
        &self,
        principal: Uuid,
        snapshot: &WorkbenchSnapshot,
        refs: &MaterialRefs,
        can_request_deletion: bool,
    ) -> Result<MaterialWire, WorkbenchError> {
        let material = &refs.registration;
        let shared_with: BTreeSet<_> = AccessService::<dyn AccessReadPort>::sharing_states(snapshot)
            .into_iter().filter(|state| !state.stopped)
            .filter_map(|state| state.share)
            .filter(|share| matches!(share.item, ideapot_domain::sharing::SharedItem::Material { material_id } if material_id == material.material_id))
            .flat_map(|share| share.recipients)
            .filter(|id| snapshot.access.facts.members.contains(id))
            .map(|id| handle(snapshot, id)).collect();
        let mut versions = Vec::with_capacity(refs.history.len());
        for version in &refs.history {
            let (extraction, extraction_reason) = if material.offline.is_some() {
                (None, None)
            } else {
                extraction_labels(version.attachment.as_ref())
            };
            versions.push(MaterialVersionWire {
                version: version.version,
                recorded_by: handle(snapshot, version.by),
                recorded_at_micros: version.at,
                reason: self.optional_body(version.reason.as_ref()).await?,
                extraction,
                extraction_reason,
                has_original: version.attachment.is_some(),
                online_issue: version
                    .connector
                    .as_ref()
                    .and_then(|source| source.issue)
                    .map(|issue| issue.describe().into()),
            });
        }
        if refs.malformed() {
            return Err(WorkbenchError::Unavailable);
        }
        let current = refs.current_attachment();
        let status = refs.status()?;
        let offline = match status.offline {
            Some(record) => Some(OfflineMaterialWire {
                kind: record.kind.into(),
                participation_context: self.body(&record.participation_context).await?,
                status: record.status.map(Into::into),
            }),
            None => None,
        };
        let mut access_losses = Vec::new();
        for change in &refs.access_losses {
            access_losses.push(ChangeReasonWire {
                reason: self.body(&change.reason).await?,
                changed_by: handle(snapshot, change.by),
                changed_at_micros: change.at,
            });
        }
        let withdrawal = match &refs.withdrawal {
            Some(change) => Some(ChangeReasonWire {
                reason: self.body(&change.reason).await?,
                changed_by: handle(snapshot, change.by),
                changed_at_micros: change.at,
            }),
            None => None,
        };
        Ok(MaterialWire {
            material_id: material.material_id,
            title: self.body(&material.title).await?,
            contributor: handle(snapshot, material.registered_by),
            registered_at_micros: refs.registered_at,
            version: refs.version,
            // A fetched online material is shared like any stored copy; one
            // that is unconfirmed, revoked or unavailable is not, and it
            // never changes except through its source.
            can_share: principal == material.registered_by
                && material.audience == MaterialAudience::Registrant
                && (material.connector.is_none() || !refs.excluded()),
            // A missing record is never revised; a new record is registered.
            can_revise: principal == material.registered_by
                && material
                    .offline
                    .as_ref()
                    .is_none_or(|record| record.kind != OfflineKind::Missing)
                && material.connector.is_none()
                && refs.withdrawal.is_none(),
            versions,
            audience: match material.audience {
                MaterialAudience::TopicMembers => "Topic members".into(),
                MaterialAudience::Registrant if principal != material.registered_by => format!(
                    "Shared with you by {}",
                    handle(snapshot, material.registered_by)
                ),
                MaterialAudience::Registrant if !shared_with.is_empty() => format!(
                    "Only me · shared with {}",
                    shared_with.into_iter().collect::<Vec<_>>().join(", ")
                ),
                MaterialAudience::Registrant => "Only me".into(),
            },
            original_location: self
                .optional_body(material.original_location.as_ref())
                .await?
                .unwrap_or_else(|| "Unknown".into()),
            // An online material shows the marker of its current version: the
            // registration's, or the one of the document fetched again.
            source_revision: self
                .optional_body(refs.source_revision_ref(principal == material.registered_by))
                .await?
                .unwrap_or_else(|| "Unknown".into()),
            authored_at_micros: material.authored_at_micros,
            channel: status.channel.into(),
            digest: current.map(|a| a.blob.digest.to_string()),
            size_bytes: current.map(|a| a.blob.size_bytes),
            extraction: status.extraction,
            extraction_reason: status.extraction_reason,
            has_original: current.is_some(),
            unconfirmed: status.unconfirmed,
            offline,
            excluded: refs.excluded(),
            can_request_deletion,
            can_withdraw: principal == material.registered_by && refs.withdrawal.is_none(),
            can_report_access_lost: !refs
                .access_losses
                .iter()
                .any(|change| change.by == principal),
            withdrawal,
            access_losses,
            online: match refs.current_connector() {
                Some(source) => Some(
                    self.online_wire(snapshot, refs, source, principal == material.registered_by)
                        .await?,
                ),
                None => None,
            },
        })
    }
    /// How S-05 shows the current online source: the label frozen when it was
    /// fetched, the closed boundary and version kind, the stored text's
    /// digest and, while unconfirmed, the reason and whether the viewer can
    /// import it again. The newer version found at the source, with its
    /// marker and digest, is the registrant's alone; the restoration lines
    /// carry handles only, like the loss lines.
    async fn online_wire(
        &self,
        snapshot: &WorkbenchSnapshot,
        refs: &MaterialRefs,
        source: &ConnectorSource,
        registrant_view: bool,
    ) -> Result<ideapot_wire::connector::OnlineMaterialWire, WorkbenchError> {
        let actionable = registrant_view && refs.source_actionable();
        let newer = match refs.newer_upstream(registrant_view) {
            Some(pending) => {
                let revision = self
                    .optional_body(pending.connector.revision.as_ref())
                    .await?
                    .filter(|marker| marker_matches_pin(&pending.connector, marker))
                    .ok_or(WorkbenchError::Unavailable)?;
                Some(ideapot_wire::connector::NewerOnlineVersionWire {
                    observed_at_micros: pending.connector.collected_at_micros,
                    version_kind: pending
                        .connector
                        .version
                        .map(|version| super::connector::version_kind_label(version).into())
                        .ok_or(WorkbenchError::Unavailable)?,
                    version: pending.compared_version,
                    revision,
                    sha256: pending
                        .connector
                        .body_sha256
                        .ok_or(WorkbenchError::Unavailable)?
                        .to_string(),
                    commit: pending
                        .connector
                        .git
                        .as_ref()
                        .and_then(|git| git.pin.as_ref())
                        .map(|pin| ideapot_wire::connector::GitCommitWire {
                            sha: pin.commit.as_str().to_owned(),
                            committed_at_micros: pin.committed_at_micros,
                        }),
                })
            }
            None => None,
        };
        // A restoration stops being shown once the same member's access is
        // recorded lost again.
        let access_restored = refs
            .access_restorations
            .iter()
            .filter(|restoration| {
                !refs
                    .access_losses
                    .iter()
                    .any(|loss| loss.by == restoration.by)
            })
            .map(|restoration| ChangeReasonWire {
                reason: ideapot_wire::connector::ONLINE_ACCESS_RESTORED_LINE.into(),
                changed_by: handle(snapshot, restoration.by),
                changed_at_micros: restoration.at,
            })
            .collect();
        let git = match (&source.git, registrant_view) {
            (Some(git), true) => Some(self.git_material_wire(refs, git).await?),
            _ => None,
        };
        let conversation = match (&source.conversation, registrant_view) {
            (Some(conversation), true) => Some(ideapot_wire::connector::ConversationMaterialWire {
                provider: CONVERSATION_PROVIDER.into(),
                unit: match conversation.unit {
                    crate::ConversationUnit::Thread => {
                        ideapot_wire::connector::ConversationUnitKindWire::Thread
                    }
                    crate::ConversationUnit::Window => {
                        ideapot_wire::connector::ConversationUnitKindWire::Window
                    }
                },
                scope_label: self.body(&conversation.label).await?,
                messages: conversation.messages,
                speakers: conversation.speakers,
            }),
            _ => None,
        };
        Ok(ideapot_wire::connector::OnlineMaterialWire {
            source: self.body(&source.provider).await?,
            boundary: source.boundary.describe().into(),
            collected_at_micros: source.collected_at_micros,
            version_kind: source
                .version
                .map(|version| super::connector::version_kind_label(version).into()),
            // The stored text's digest stays with the registrant.
            sha256: source
                .body_sha256
                .filter(|_| registrant_view)
                .map(|digest| digest.to_string()),
            issue: source.issue.map(|issue| issue.describe().into()),
            can_import_again: refs.can_import_again(registrant_view),
            scope_revoked: refs.scope_revoked(),
            // Only a document registered on a branch has later versions.
            can_refresh: actionable
                && !refs.is_unconfirmed()
                && source
                    .git
                    .as_ref()
                    .is_none_or(|git| matches!(git.reference, crate::GitReference::Branch(_))),
            newer,
            access_restored,
            git,
            conversation,
        })
    }
    /// The registrant's view of a Git document: its location (parsed from the
    /// stored `original_location`), the reference as requested and, once
    /// read, the commit and blob it was pinned at.
    async fn git_material_wire(
        &self,
        refs: &MaterialRefs,
        git: &crate::GitSource,
    ) -> Result<ideapot_wire::connector::GitMaterialWire, WorkbenchError> {
        use ideapot_wire::connector::{GitRefKindWire, ReviewedAtSourceWire};
        let location = self
            .optional_body(refs.registration.original_location.as_ref())
            .await?
            .ok_or(WorkbenchError::Unavailable)?;
        let (repository, path) =
            crate::parse_git_location(&location).ok_or(WorkbenchError::Unavailable)?;
        let (ref_kind, reference) = match &git.reference {
            crate::GitReference::Branch(name) => (GitRefKindWire::Branch, self.body(name).await?),
            crate::GitReference::Tag(name) => (GitRefKindWire::Tag, self.body(name).await?),
            crate::GitReference::Commit(commit) => {
                (GitRefKindWire::Commit, commit.as_str().to_owned())
            }
        };
        Ok(ideapot_wire::connector::GitMaterialWire {
            repository: repository.to_owned(),
            path: path.to_owned(),
            ref_kind,
            reference,
            tracked: ref_kind == GitRefKindWire::Branch,
            commit: git.pin.as_ref().map(|pin| pin.commit.as_str().to_owned()),
            committed_at_micros: git.pin.as_ref().map(|pin| pin.committed_at_micros),
            blob: git.pin.as_ref().map(|pin| pin.blob.as_str().to_owned()),
            // Only a confirmed branch document has a reviewed commit to find
            // again.
            reviewed_at_source: refs.reviewed_at_source(git).map(|reviewed| match reviewed {
                crate::ReviewedAtSource::Reachable => ReviewedAtSourceWire::Reachable,
                crate::ReviewedAtSource::Unavailable => ReviewedAtSourceWire::Unavailable,
            }),
        })
    }
    /// The binary original of version `version` (default: the current one)
    /// of a material the principal can see (AD-8): the committed attachment
    /// metadata and the verified bytes. Not visible, no such version or no
    /// original → `NotFound`, which never reveals existence.
    pub async fn original(
        &self,
        blobs: &dyn BlobStorePort,
        principal: Uuid,
        topic_id: Uuid,
        material_id: Uuid,
        version: Option<u64>,
    ) -> Result<(MaterialAttachment, String, Vec<u8>), WorkbenchError> {
        let snapshot = self.snapshot(principal, topic_id).await?;
        let fold = Fold::from_snapshot(&snapshot);
        if !usable_material(principal, &snapshot, &fold, material_id) {
            return Err(WorkbenchError::NotFound);
        }
        let refs = fold
            .materials
            .get(&material_id)
            .ok_or(WorkbenchError::NotFound)?;
        if refs.malformed() {
            return Err(WorkbenchError::Unavailable);
        }
        let selected = refs
            .at_version(version.unwrap_or(refs.version))
            .ok_or(WorkbenchError::NotFound)?;
        let attachment = selected
            .attachment
            .as_ref()
            .ok_or(WorkbenchError::NotFound)?;
        if self
            .content
            .attachment(material_id, selected.version)
            .await?
            .as_ref()
            != Some(attachment)
        {
            return Err(WorkbenchError::Unavailable);
        }
        let title = self.body(&refs.registration.title).await?;
        let bytes = blobs.get(&attachment.blob).await.map_err(blob_error)?;
        let current = self.snapshot(principal, topic_id).await?;
        let current_fold = Fold::from_snapshot(&current);
        if !usable_material(principal, &current, &current_fold, material_id) {
            return Err(WorkbenchError::NotFound);
        }
        self.reauthorize(principal, &snapshot).await?;
        Ok((attachment.clone(), title, bytes))
    }
    /// The administrators the right to ask for deletion of `refs` is judged
    /// with. The registrant needs none, so the policy is read only when it can
    /// matter.
    async fn administrators_for(
        &self,
        principal: Uuid,
        refs: &MaterialRefs,
    ) -> Result<crate::SharingAdministrators, WorkbenchError> {
        if principal != refs.registration.registered_by {
            Ok(self.access.sharing_administrators().await?)
        } else {
            Ok(crate::SharingAdministrators::default())
        }
    }
    /// What a reader may ask to delete, over the visible materials: read the
    /// policy once, and only if some visible text belongs to someone else.
    async fn deletion_administrators(
        &self,
        principal: Uuid,
        fold: &Fold,
        allowed: &BTreeSet<Uuid>,
    ) -> Result<crate::SharingAdministrators, WorkbenchError> {
        let needed = allowed
            .iter()
            .filter_map(|id| fold.materials.get(id))
            .any(|refs| principal != refs.registration.registered_by);
        if needed {
            Ok(self.access.sharing_administrators().await?)
        } else {
            Ok(crate::SharingAdministrators::default())
        }
    }
    /// The progress answer for a visible material whose original text is
    /// blocked: only a reader who may ask about the deletion learns of it,
    /// everyone else gets what a missing material gets. Built before any
    /// metadata or content is read.
    async fn pending_read(
        &self,
        principal: Uuid,
        snapshot: &WorkbenchSnapshot,
        refs: &MaterialRefs,
    ) -> Result<(MaterialReadWire, crate::LedgerPosition), WorkbenchError> {
        let administrators = Box::pin(self.administrators_for(principal, refs)).await?;
        if !refs.deletion_requestable_by(principal, &administrators) {
            return Err(WorkbenchError::NotFound);
        }
        self.reauthorize(principal, snapshot).await?;
        Ok((
            MaterialReadWire::Pending {
                material_id: refs.registration.material_id,
            },
            snapshot.access.authorization_position,
        ))
    }
    /// The material's detail where its text may be read, or only that its
    /// deletion is unconfirmed. Never a body in the second case.
    pub async fn material_read(
        &self,
        principal: Uuid,
        topic_id: Uuid,
        material_id: Uuid,
        version: Option<u64>,
    ) -> Result<MaterialReadWire, WorkbenchError> {
        self.material_read_reflected(principal, topic_id, material_id, version)
            .await
            .map(|(value, _)| value)
    }

    pub async fn material(
        &self,
        principal: Uuid,
        topic_id: Uuid,
        material_id: Uuid,
        version: Option<u64>,
    ) -> Result<MaterialDetailWire, WorkbenchError> {
        self.material_reflected(principal, topic_id, material_id, version)
            .await
            .map(|(value, _)| value)
    }

    /// The detail of a material whose text may be read; a material whose
    /// deletion was requested is `NotFound` here (see [`Self::material_read`]).
    pub async fn material_reflected(
        &self,
        principal: Uuid,
        topic_id: Uuid,
        material_id: Uuid,
        version: Option<u64>,
    ) -> Result<(MaterialDetailWire, crate::LedgerPosition), WorkbenchError> {
        match Box::pin(self.material_read_reflected(principal, topic_id, material_id, version))
            .await?
        {
            (MaterialReadWire::Available(detail), position) => Ok((*detail, position)),
            (MaterialReadWire::Pending { .. }, _) => Err(WorkbenchError::NotFound),
        }
    }

    pub async fn material_read_reflected(
        &self,
        principal: Uuid,
        topic_id: Uuid,
        material_id: Uuid,
        version: Option<u64>,
    ) -> Result<(MaterialReadWire, crate::LedgerPosition), WorkbenchError> {
        let snapshot = self.snapshot(principal, topic_id).await?;
        let fold = Fold::from_snapshot(&snapshot);
        if !allowed_materials(principal, &snapshot, &fold).contains(&material_id) {
            return Err(WorkbenchError::NotFound);
        }
        let material = fold
            .materials
            .get(&material_id)
            .ok_or(WorkbenchError::NotFound)?;
        if material.text_blocked() {
            return Box::pin(self.pending_read(principal, &snapshot, material)).await;
        }
        let selected = material
            .at_version(version.unwrap_or(material.version))
            .ok_or(WorkbenchError::NotFound)?;
        let newer_body =
            match material.newer_upstream(principal == material.registration.registered_by) {
                Some(pending) => Some(self.body(&pending.body).await?),
                None => None,
            };
        let administrators = Box::pin(self.administrators_for(principal, material)).await?;
        let detail = MaterialDetailWire {
            material: self
                .material_metadata(
                    principal,
                    &snapshot,
                    material,
                    material.deletion_requestable_by(principal, &administrators),
                )
                .await?,
            body: self.body(&selected.body).await?,
            newer_body,
        };
        // A request that committed while the text was being fetched wins:
        // the fetched body is dropped, not returned.
        let current = self.snapshot(principal, topic_id).await?;
        let current_fold = Fold::from_snapshot(&current);
        if !allowed_materials(principal, &current, &current_fold).contains(&material_id) {
            return Err(WorkbenchError::NotFound);
        }
        if let Some(blocked) = current_fold
            .materials
            .get(&material_id)
            .filter(|refs| refs.text_blocked())
        {
            return Box::pin(self.pending_read(principal, &current, blocked)).await;
        }
        self.reauthorize(principal, &snapshot).await?;
        Ok((
            MaterialReadWire::Available(Box::new(detail)),
            snapshot.access.authorization_position,
        ))
    }
    pub async fn objections(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<Vec<ObjectionReadModel>, WorkbenchError> {
        let snapshot = self.snapshot(principal, topic_id).await?;
        let fold = Fold::from_snapshot(&snapshot);
        let allowed = allowed_materials(principal, &snapshot, &fold);
        let mut models = objection_models(&snapshot, &allowed);
        let current = self.snapshot(principal, topic_id).await?;
        let current_fold = Fold::from_snapshot(&current);
        let still_allowed = allowed_materials(principal, &current, &current_fold);
        for model in &mut models {
            if model
                .cited_evidence
                .as_ref()
                .is_some_and(|citation| !still_allowed.contains(&citation.material_id))
            {
                model.cited_evidence = None;
                model.inaccessible_evidence_count = 1;
            }
        }
        self.reauthorize(principal, &snapshot).await?;
        Ok(models)
    }

    async fn objection_wire(
        &self,
        model: ObjectionReadModel,
        snapshot: &WorkbenchSnapshot,
    ) -> Result<ObjectionWire, WorkbenchError> {
        let mut positions = Vec::new();
        for position in model.positions {
            positions.push(ObjectionPositionWire {
                member: handle(snapshot, position.member),
                known_reason: self.optional_body(position.known_reason.as_ref()).await?,
                recorded_at_micros: position.recorded_at_micros,
            });
        }
        let mut resolutions = Vec::new();
        let mut correction = None;
        for resolution in model.resolutions {
            if let Some(event_id) = resolution.review_event_id {
                if let Some(index) = snapshot
                    .events
                    .iter()
                    .position(|event| event.header.event_id == event_id)
                {
                    if let DomainEvent::ClaimReviewed(review) = &snapshot.events[index].event {
                        let previous =
                            snapshot.events[..index]
                                .iter()
                                .rev()
                                .find_map(|record| match &record.event {
                                    DomainEvent::ClaimRecorded(event)
                                        if event.claim_id == model.claim_id =>
                                    {
                                        Some(event.state)
                                    }
                                    DomainEvent::ClaimReviewed(event)
                                        if event.claim_id == model.claim_id =>
                                    {
                                        Some(event.state)
                                    }
                                    _ => None,
                                });
                        if let Some(previous) = previous {
                            correction = Some(ObjectionCorrectionWire {
                                previous_state: state_label(previous).into(),
                                state: state_label(review.state).into(),
                                result: self.body(&review.result).await?,
                            });
                        }
                    }
                }
            }
            resolutions.push(ObjectionResolutionWire {
                status: objection_status_label(resolution.status).into(),
                resolved_by: handle(snapshot, resolution.resolved_by),
                known_reason: self.optional_body(resolution.known_reason.as_ref()).await?,
                recorded_at_micros: resolution.recorded_at_micros,
            });
        }
        Ok(ObjectionWire {
            objection_id: model.objection_id,
            version: model.version,
            status: objection_status_label(model.status).into(),
            raised_by: handle(snapshot, model.raised_by),
            raised_at_micros: model.raised_at_micros,
            cited_evidence: model.cited_evidence.map(|citation| MaterialCitationWire {
                material_id: citation.material_id,
                version: citation.version,
            }),
            inaccessible_evidence_count: model.inaccessible_evidence_count,
            reason: self.body(&model.reason).await?,
            positions,
            resolutions,
            correction,
        })
    }
    async fn profile_wire(
        &self,
        snapshot: &WorkbenchSnapshot,
        fold: &Fold,
    ) -> Result<TopicProfileWire, WorkbenchError> {
        let mut history = Vec::with_capacity(fold.profile_history.len());
        for (index, revision) in fold.profile_history.iter().enumerate() {
            history.push(ProfileHistoryWire {
                version: index as u64 + 1,
                requirements: self.body(&revision.requirements).await?,
                constraints: self.body(&revision.constraints).await?,
                desired_outputs: self.body(&revision.desired_outputs).await?,
                product_owner: super::member_name(snapshot, revision.product_owner),
                reason: self.body(&revision.reason).await?,
                changed_by: handle(snapshot, revision.by),
                changed_at_micros: revision.at,
            });
        }
        let owner = fold
            .profile_history
            .last()
            .map(|revision| revision.product_owner)
            .or(fold.opening_owner)
            .ok_or(WorkbenchError::Unavailable)?;
        let (requirements, constraints, desired_outputs, change) = match history.last() {
            Some(latest) => (
                latest.requirements.clone(),
                latest.constraints.clone(),
                latest.desired_outputs.clone(),
                Some(ChangeReasonWire {
                    reason: latest.reason.clone(),
                    changed_by: latest.changed_by.clone(),
                    changed_at_micros: latest.changed_at_micros,
                }),
            ),
            None => Default::default(),
        };
        Ok(TopicProfileWire {
            version: history.len() as u64,
            requirements,
            constraints,
            desired_outputs,
            product_owner: super::member_name(snapshot, owner),
            change,
            history,
        })
    }

    pub async fn read(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<TopicWorkbenchWire, WorkbenchError> {
        self.read_reflected(principal, topic_id)
            .await
            .map(|(value, _)| value)
    }

    pub async fn read_reflected(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<(TopicWorkbenchWire, crate::LedgerPosition), WorkbenchError> {
        let snapshot = self.snapshot(principal, topic_id).await?;
        let fold = Fold::from_snapshot(&snapshot);
        let allowed = allowed_materials(principal, &snapshot, &fold);
        let relay = super::client_relay::fold_client_relay(&snapshot)?;
        let concept = super::concept::impact::ConceptImpact::of(&snapshot)?;
        let purpose = fold.purpose.as_ref().ok_or(WorkbenchError::Unavailable)?;
        let mut view = TopicWorkbenchWire {
            schema_version: WORKBENCH_SCHEMA_VERSION,
            topic_id,
            title: self
                .body(fold.title.as_ref().ok_or(WorkbenchError::Unavailable)?)
                .await?,
            purpose: self.body(purpose).await?,
            purpose_version: purpose.version,
            purpose_change: match &fold.purpose_change {
                Some(change) => Some(ChangeReasonWire {
                    reason: self.body(&change.reason).await?,
                    changed_by: handle(&snapshot, change.by),
                    changed_at_micros: change.at,
                }),
                None => None,
            },
            profile: self.profile_wire(&snapshot, &fold).await?,
            topic_version: snapshot.access.facts.version,
            read_at_micros: self.clock.now_micros(),
            related_members: Vec::new(),
            invariants: Vec::new(),
            materials: Vec::new(),
            claims: Vec::new(),
            client_statements: relay
                .statements
                .iter()
                .map(|statement| {
                    let recorded = &statement.recorded;
                    let (kind, question) = statement_kind(recorded.kind);
                    ClientStatementCandidateWire {
                        statement: recorded.statement,
                        version: statement.version,
                        kind,
                        question,
                        recorder: super::member_name(&snapshot, recorded.recorder),
                        source_time_micros: statement.current.source_time_micros,
                        superseded_by: statement.superseded_by,
                    }
                })
                .collect(),
            relations: Vec::new(),
            summary: Vec::new(),
            inaccessible_evidence_count: 0,
            pending_deletions: Vec::new(),
        };
        for (id, reason) in &fold.related {
            view.related_members.push(RelatedMemberWire {
                handle: handle(&snapshot, *id),
                reason: self.body(reason).await?,
            });
        }
        for (id, refs) in &fold.invariants {
            let mut history = Vec::with_capacity(refs.history.len());
            for entry in &refs.history {
                history.push(InvariantHistoryWire {
                    version: entry.version,
                    statement: self.body(&entry.statement).await?,
                    source: self.body(&entry.source).await?,
                    applicability: self.body(&entry.applicability).await?,
                    reason: match &entry.reason {
                        Some(reason) => Some(self.body(reason).await?),
                        None => None,
                    },
                    changed_by: handle(&snapshot, entry.by),
                    changed_at_micros: entry.at,
                });
            }
            view.invariants.push(InvariantWire {
                invariant_id: *id,
                version: refs.version,
                statement: self.body(&refs.statement).await?,
                source: self.body(&refs.source).await?,
                applicability: self.body(&refs.applicability).await?,
                status: "Proposed".into(),
                history,
                latest_change: match &refs.latest_change {
                    Some(change) => Some(ChangeReasonWire {
                        reason: self.body(&change.reason).await?,
                        changed_by: handle(&snapshot, change.by),
                        changed_at_micros: change.at,
                    }),
                    None => None,
                },
            });
        }
        let administrators =
            Box::pin(self.deletion_administrators(principal, &fold, &allowed)).await?;
        for id in &allowed {
            let material = &fold.materials[id];
            // A blocked text gets no row here: its progress row is built
            // from identifiers alone below.
            if material.text_blocked() {
                continue;
            }
            view.materials.push(
                self.material_metadata(
                    principal,
                    &snapshot,
                    material,
                    material.deletion_requestable_by(principal, &administrators),
                )
                .await?,
            );
        }
        let mut denied = BTreeSet::new();
        for (id, refs) in &fold.claims {
            let current = &refs.current;
            let mut evidence = Vec::new();
            let mut claim_denied = BTreeSet::new();
            for citation in &current.evidence {
                if allowed.contains(&citation.material_id) {
                    evidence.push(MaterialCitationWire {
                        material_id: citation.material_id,
                        version: citation.version,
                    });
                } else {
                    claim_denied.insert(citation.material_id);
                    denied.insert(citation.material_id);
                }
            }
            let mut review_history = Vec::new();
            for review in &refs.reviews {
                review_history.push(ClaimReviewWire {
                    previous_state: review.previous.map(|state| state_label(state).into()),
                    state: state_label(review.state).into(),
                    reviewer: handle(&snapshot, review.reviewer),
                    recorded_at_micros: review.at,
                    result: self.optional_body(review.result.as_ref()).await?,
                    condition: self.optional_body(review.condition.as_ref()).await?,
                });
            }
            view.claims.push(ClaimWire {
                claim_id: *id,
                version: refs.version,
                body: self.body(&current.body).await?,
                form: form_label(current.form).into(),
                state: state_label(current.state).into(),
                contributor: handle(&snapshot, current.contributor),
                private_material_revisions: evidence
                    .iter()
                    .filter_map(|citation| {
                        private_material_revision(principal, &snapshot, &fold, citation)
                    })
                    .collect(),
                evidence,
                interprets: current
                    .interprets
                    .as_deref()
                    .unwrap_or_default()
                    .iter()
                    .map(|citation| {
                        let statement = relay
                            .statement_by_id(citation.statement_id)
                            .ok_or(WorkbenchError::Unavailable)?;
                        Ok(ClientStatementCitationWire {
                            statement: statement.recorded.statement,
                            version: citation.version,
                        })
                    })
                    .collect::<Result<Vec<_>, WorkbenchError>>()?,
                inaccessible_evidence_count: u32::try_from(claim_denied.len()).unwrap_or(u32::MAX),
                evidence_unavailable_count: 0,
                condition: self.optional_body(current.condition.as_ref()).await?,
                scope: self.optional_body(current.scope.as_ref()).await?,
                review_history,
                objections: Vec::new(),
                ai_proposed: current.proposal_origin.is_some(),
                meaning_corrections: concept
                    .stale_for(*id)
                    .iter()
                    .map(|stale| ClaimMeaningCorrectionWire {
                        concept: stale.concept,
                        meaning: stale.meaning,
                        linked_version: stale.linked_version,
                        current_version: stale.current_version,
                    })
                    .collect(),
            });
        }
        for model in objection_models(&snapshot, &allowed) {
            if let Some(claim) = view
                .claims
                .iter_mut()
                .find(|claim| claim.claim_id == model.claim_id)
            {
                claim
                    .objections
                    .push(self.objection_wire(model, &snapshot).await?);
            }
        }
        for relation in &fold.relations {
            view.relations.push(ClaimRelationWire {
                claim_id: relation.claim_id,
                related_claim_id: relation.related_claim_id,
                kind: relation_label(relation.kind).into(),
                status: if relation.kind == RelationKind::Disputes {
                    "unresolved"
                } else {
                    "Recorded"
                }
                .into(),
            });
        }
        let current = self.snapshot(principal, topic_id).await?;
        let current_fold = Fold::from_snapshot(&current);
        let still_allowed = allowed_materials(principal, &current, &current_fold);
        view.materials.retain(|material| {
            still_allowed.contains(&material.material_id)
                && !current_fold
                    .materials
                    .get(&material.material_id)
                    .is_some_and(MaterialRefs::text_blocked)
        });
        // The right to ask is judged again with the policy as it is now: a
        // grant revoked while this read ran must not leave a progress row.
        let administrators =
            Box::pin(self.deletion_administrators(principal, &current_fold, &still_allowed))
                .await?;
        for material in &mut view.materials {
            material.can_request_deletion = current_fold
                .materials
                .get(&material.material_id)
                .is_some_and(|refs| refs.deletion_requestable_by(principal, &administrators));
        }
        view.pending_deletions = current_fold
            .materials
            .iter()
            .filter(|(id, refs)| {
                still_allowed.contains(*id)
                    && refs.text_blocked()
                    && refs.deletion_requestable_by(principal, &administrators)
            })
            .map(|(id, _)| PendingDeletionWire { material_id: *id })
            .collect();
        // A reader who may not ask about a deletion is told nothing of the
        // blocked material: no id, no version and no count of the citation.
        let blocked_from_reader: BTreeSet<Uuid> = current_fold
            .materials
            .iter()
            .filter(|(_, refs)| {
                refs.text_blocked() && !refs.deletion_requestable_by(principal, &administrators)
            })
            .map(|(id, _)| *id)
            .collect();
        for claim in &mut view.claims {
            for objection in &mut claim.objections {
                let cited = objection
                    .cited_evidence
                    .as_ref()
                    .map(|citation| citation.material_id);
                if let Some(material_id) = cited {
                    if !still_allowed.contains(&material_id) {
                        objection.cited_evidence = None;
                        objection.inaccessible_evidence_count = 1;
                    } else if blocked_from_reader.contains(&material_id) {
                        objection.cited_evidence = None;
                    }
                }
            }
            let previous = claim.evidence.len();
            let mut blocked = 0;
            claim.evidence.retain(|citation| {
                if !still_allowed.contains(&citation.material_id) {
                    denied.insert(citation.material_id);
                    false
                } else if blocked_from_reader.contains(&citation.material_id) {
                    blocked += 1;
                    false
                } else {
                    true
                }
            });
            claim.private_material_revisions.retain(|revision| {
                let ChangeTargetWire::Material { id } = revision.cause.target else {
                    return false;
                };
                still_allowed.contains(&id)
            });
            claim.inaccessible_evidence_count = claim.inaccessible_evidence_count.saturating_add(
                u32::try_from(previous - claim.evidence.len() - blocked).unwrap_or(u32::MAX),
            );
            claim.evidence_unavailable_count = u32::try_from(
                claim
                    .evidence
                    .iter()
                    .filter(|citation| {
                        still_allowed.contains(&citation.material_id)
                            && current_fold
                                .materials
                                .get(&citation.material_id)
                                .is_some_and(MaterialRefs::unavailable)
                    })
                    .map(|citation| citation.material_id)
                    .collect::<BTreeSet<_>>()
                    .len(),
            )
            .unwrap_or(u32::MAX);
        }
        self.reauthorize(principal, &snapshot).await?;
        view.inaccessible_evidence_count = u32::try_from(denied.len()).unwrap_or(u32::MAX);
        view.summary = summarize(&view, denied.len());
        Ok((view, snapshot.access.authorization_position))
    }
}
fn summary_item(text: impl Into<String>, claim_ids: Vec<Uuid>) -> SummaryItemWire {
    SummaryItemWire {
        text: text.into(),
        claim_ids,
    }
}
fn append_scope(text: &mut String, claim: &ClaimWire) {
    if let Some(scope) = &claim.scope {
        text.push_str("; valid scope: ");
        text.push_str(scope);
    }
}
fn scoped_text(claim: &ClaimWire, mut text: String) -> String {
    append_scope(&mut text, claim);
    text
}
fn summarize(view: &TopicWorkbenchWire, denied: usize) -> Vec<SummarySectionWire> {
    let mut sections: Vec<_> = SummarySectionCode::ALL
        .into_iter()
        .map(|section| SummarySectionWire {
            section,
            items: Vec::new(),
        })
        .collect();
    sections[0]
        .items
        .push(summary_item(&view.purpose, Vec::new()));
    let by_id: BTreeMap<_, _> = view
        .claims
        .iter()
        .map(|claim| (claim.claim_id, claim))
        .collect();
    let judgments: BTreeSet<_> = view
        .relations
        .iter()
        .filter(|relation| relation.kind == "Depends on")
        .map(|relation| relation.claim_id)
        .collect();
    for id in judgments {
        let Some(claim) = by_id.get(&id) else {
            continue;
        };
        let mut text = format!("{} — {}", claim.body, claim.state);
        if claim.state == "If premise" {
            text.push_str(" (not adopted as true)");
        }
        if let Some(condition) = &claim.condition {
            text.push_str(&format!("; condition: {condition}"));
        }
        append_scope(&mut text, claim);
        let mut links = vec![id];
        let mut visited = BTreeSet::from([id]);
        let mut pending = vec![id];
        while let Some(from) = pending.pop() {
            for relation in view
                .relations
                .iter()
                .filter(|relation| relation.kind == "Depends on" && relation.claim_id == from)
            {
                if !visited.insert(relation.related_claim_id) {
                    continue;
                }
                let Some(premise) = by_id.get(&relation.related_claim_id) else {
                    continue;
                };
                let qualification = match premise.state.as_str() {
                    "Conditional assumption" => "depends on an unverified conditional assumption",
                    "If premise" => "depends on an if-premise (not adopted as true)",
                    _ => "depends on",
                };
                text.push_str(&format!(
                    "; {qualification}: {} [{}]",
                    premise.body, premise.state
                ));
                if let Some(condition) = &premise.condition {
                    text.push_str(&format!("; condition: {condition}"));
                }
                append_scope(&mut text, premise);
                links.push(premise.claim_id);
                pending.push(premise.claim_id);
            }
        }
        sections[1].items.push(summary_item(text, links));
    }
    for claim in &view.claims {
        match claim.state.as_str() {
            "Verified fact" => {
                // A reviewed observation may still be a conditional judgment in this context.
                let item = sections[1]
                    .items
                    .iter()
                    .find(|item| item.claim_ids.first() == Some(&claim.claim_id))
                    .cloned()
                    .unwrap_or_else(|| {
                        summary_item(
                            scoped_text(claim, format!("{} — Verified fact", claim.body)),
                            vec![claim.claim_id],
                        )
                    });
                sections[2].items.push(item);
            }
            "Conditional assumption" | "If premise" => {
                let qualifier = if claim.state == "If premise" {
                    " (not adopted as true)"
                } else {
                    " (unverified)"
                };
                let condition = claim.condition.as_deref().unwrap_or("none recorded");
                sections[3].items.push(summary_item(
                    scoped_text(
                        claim,
                        format!(
                            "{} — {}{qualifier}; condition: {condition}",
                            claim.body, claim.state
                        ),
                    ),
                    vec![claim.claim_id],
                ));
            }
            "Uncertainty" => sections[4].items.push(summary_item(
                scoped_text(claim, format!("{} — Uncertainty", claim.body)),
                vec![claim.claim_id],
            )),
            _ => {}
        }
    }
    for invariant in &view.invariants {
        sections[3].items.push(summary_item(
            format!(
                "{} — Proposed; source: {}; applicability: {}",
                invariant.statement, invariant.source, invariant.applicability
            ),
            Vec::new(),
        ));
    }
    for relation in view
        .relations
        .iter()
        .filter(|relation| relation.kind == "Disputes")
    {
        if let (Some(from), Some(to)) = (
            by_id.get(&relation.claim_id),
            by_id.get(&relation.related_claim_id),
        ) {
            sections[4].items.push(summary_item(
                format!(
                    "{} disputes {} — unresolved",
                    scoped_text(from, from.body.clone()),
                    scoped_text(to, to.body.clone())
                ),
                vec![from.claim_id, to.claim_id],
            ));
        }
    }
    if denied > 0 {
        sections[4].items.push(summary_item(
            format!("{denied} cited evidence item(s) you cannot access — a limit of independent review, not a rebuttal"),
            Vec::new(),
        ));
    }
    for claim in view
        .claims
        .iter()
        .filter(|claim| claim.state == "Conditional assumption" && claim.condition.is_some())
    {
        sections[5].items.push(summary_item(
            format!("Review conditional assumption: {}", claim.body),
            vec![claim.claim_id],
        ));
    }
    sections
}

/// `MaterialWire::channel` of an offline record.
const OFFLINE_CHANNEL: &str = "Offline record";
const ONLINE_CHANNEL: &str = "Online material";
const GIT_CHANNEL: &str = "Git document";
const CONVERSATION_CHANNEL: &str = "Slack conversation";
/// `ConversationMaterialWire::provider` of a Slack conversation.
const CONVERSATION_PROVIDER: &str = "Slack";

/// `OfflineMaterialWire::kind` of an offline record.
fn offline_kind_label(kind: OfflineKind) -> &'static str {
    match kind {
        OfflineKind::Record => "Direct record",
        OfflineKind::Explanation => "Recorder explanation",
        OfflineKind::Missing => "Missing record",
    }
}

/// `OfflineMaterialWire::status` of an offline record; a direct record is citable.
fn offline_status_label(kind: OfflineKind) -> Option<&'static str> {
    match kind {
        OfflineKind::Record => None,
        OfflineKind::Explanation => Some("Recorder explanation — not verified"),
        OfflineKind::Missing => Some("Missing record — not evidence"),
    }
}

/// `MaterialWire::extraction` label and reason of one version's original.
fn extraction_labels(attachment: Option<&MaterialAttachment>) -> (Option<String>, Option<String>) {
    match attachment {
        None => (None, None),
        Some(attachment) => match attachment.extraction {
            ExtractionState::Extracted => (Some("Extracted".into()), None),
            ExtractionState::Unconfirmed => (
                Some("Extraction unconfirmed".into()),
                Some(
                    attachment
                        .extraction_issue
                        .map_or("Not extracted", |issue| issue.describe())
                        .into(),
                ),
            ),
        },
    }
}
pub(crate) fn required(value: &str, reason: &'static str) -> Result<(), WorkbenchError> {
    if value.trim().is_empty() {
        Err(WorkbenchError::Invalid(reason.into()))
    } else {
        Ok(())
    }
}
fn parse_state(value: &str) -> Result<EpistemicState, WorkbenchError> {
    match value {
        "Verified fact" => Ok(EpistemicState::VerifiedFact),
        "Conditional assumption" => Ok(EpistemicState::ConditionalAssumption),
        "If premise" => Ok(EpistemicState::IfPremise),
        "Uncertainty" => Ok(EpistemicState::Uncertainty),
        _ => Err(WorkbenchError::Invalid(
            "Choose a verification state".into(),
        )),
    }
}
fn parse_form(value: &str) -> Result<ContributionForm, WorkbenchError> {
    match value {
        "Claim" => Ok(ContributionForm::Claim),
        "Opinion" => Ok(ContributionForm::Opinion),
        "Insight" => Ok(ContributionForm::Insight),
        _ => Err(WorkbenchError::Invalid("Choose a contribution form".into())),
    }
}
/// Whether an observation's stored marker text is what its source's pin says:
/// a Git document's marker is the hex of the commit it is pinned at, so any
/// other text is a record that contradicts itself. Other sources have no pin.
pub(crate) fn marker_matches_pin(connector: &ConnectorSource, marker: &str) -> bool {
    connector
        .git
        .as_ref()
        .and_then(|git| git.pin.as_ref())
        .is_none_or(|pin| pin.commit.as_str() == marker)
}

pub(crate) fn content(
    writes: &mut Vec<ContentWrite>,
    ids: &dyn IdPort,
    body: String,
) -> ContentRef {
    let reference = ContentRef {
        content_id: ids.next_uuid(),
        version: 1,
    };
    writes.push(ContentWrite {
        reference: reference.clone(),
        body,
    });
    reference
}
fn optional_content(
    writes: &mut Vec<ContentWrite>,
    ids: &dyn IdPort,
    body: Option<String>,
) -> Option<ContentRef> {
    body.filter(|body| !body.trim().is_empty())
        .map(|body| content(writes, ids, body))
}
fn citations(
    citations: Vec<MaterialCitationWire>,
    allowed: &BTreeSet<Uuid>,
    fold: &Fold,
    expected: &mut BTreeMap<Uuid, u64>,
) -> Result<Vec<MaterialCitation>, WorkbenchError> {
    let mut result = Vec::new();
    let mut seen = BTreeSet::new();
    for citation in citations {
        let material = fold
            .materials
            .get(&citation.material_id)
            .ok_or(WorkbenchError::NotFound)?;
        if !allowed.contains(&citation.material_id) {
            return Err(WorkbenchError::NotFound);
        }
        // A blocked text is refused like a material that does not exist: the
        // reader is not told a deletion was requested.
        if material.text_blocked() {
            return Err(WorkbenchError::NotFound);
        }
        if material.malformed() {
            return Err(WorkbenchError::Unavailable);
        }
        if material.excluded() {
            return Err(WorkbenchError::Invalid(
                if material.unavailable() {
                    "Withdrawn or unavailable material cannot be cited as evidence"
                } else if material.registration.connector.is_some() && material.is_unconfirmed() {
                    "Online material whose source was not fetched cannot be cited as evidence"
                } else if material.scope_revoked() {
                    "Material whose connector scope was revoked cannot be cited as evidence"
                } else {
                    "Material with unconfirmed extraction cannot be cited as evidence"
                }
                .into(),
            ));
        }
        if citation.version != material.version {
            return Err(WorkbenchError::Conflict);
        }
        expected.insert(
            citation.material_id,
            fold.versions
                .get(&citation.material_id)
                .copied()
                .unwrap_or_default(),
        );
        // A connector material is citable only while its scope is granted: the
        // commit expects the scope stream at the version this snapshot saw, so
        // a revocation committed meanwhile is a `Conflict`.
        if material.registration.connector.is_some() {
            let scope_stream = ideapot_domain::connector::connector_scope_stream_id(
                material.registration.topic_id,
            );
            expected.insert(
                scope_stream,
                fold.versions
                    .get(&scope_stream)
                    .copied()
                    .unwrap_or_default(),
            );
        }
        if seen.insert((citation.material_id, citation.version)) {
            result.push(MaterialCitation {
                material_id: citation.material_id,
                version: citation.version,
            });
        }
    }
    Ok(result)
}
fn claim_state(snapshot: &WorkbenchSnapshot, claim_id: Uuid) -> ideapot_domain::claim::ClaimState {
    let mut state = ideapot_domain::claim::ClaimState::default();
    for recorded in snapshot
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == claim_id)
    {
        ideapot_domain::claim::evolve(&mut state, &recorded.event);
    }
    state
}

fn objection_state(
    snapshot: &WorkbenchSnapshot,
    objection_id: Uuid,
) -> ideapot_domain::claim::ObjectionState {
    let mut state = ideapot_domain::claim::ObjectionState::default();
    for recorded in snapshot
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == objection_id)
    {
        ideapot_domain::claim::evolve_objection(&mut state, &recorded.event);
    }
    state
}

pub(crate) fn objection_status_label(
    status: ideapot_domain::claim::ObjectionStatus,
) -> &'static str {
    use ideapot_domain::claim::ObjectionStatus;
    match status {
        ObjectionStatus::Reviewing => "Reviewing",
        ObjectionStatus::Accepted => "Accepted",
        ObjectionStatus::Unresolved => "Unresolved",
        ObjectionStatus::Rejected => "Rejected",
    }
}

pub(crate) fn objection_models(
    snapshot: &WorkbenchSnapshot,
    allowed: &BTreeSet<Uuid>,
) -> Vec<ObjectionReadModel> {
    let mut objections = BTreeMap::new();
    for record in &snapshot.events {
        match &record.event {
            DomainEvent::ObjectionRaised(event) => {
                let hidden = event
                    .cited_evidence
                    .as_ref()
                    .is_some_and(|citation| !allowed.contains(&citation.material_id));
                objections.insert(
                    event.objection_id,
                    ObjectionReadModel {
                        objection_id: event.objection_id,
                        claim_id: event.claim_id,
                        claim_version: event.claim_version,
                        version: 1,
                        status: ideapot_domain::claim::ObjectionStatus::Reviewing,
                        reason: event.reason.clone(),
                        raised_by: event.raised_by,
                        raised_at_micros: record.header.recorded_at,
                        raised_event_id: record.header.event_id,
                        cited_evidence: event.cited_evidence.clone().filter(|_| !hidden),
                        inaccessible_evidence_count: u32::from(hidden),
                        positions: Vec::new(),
                        resolutions: Vec::new(),
                    },
                );
            }
            DomainEvent::ObjectionPositionMaintained(event) => {
                if let Some(objection) = objections.get_mut(&event.objection_id) {
                    objection.version += 1;
                    objection.positions.push(ObjectionPositionReadModel {
                        member: event.member,
                        known_reason: event.known_reason.clone(),
                        recorded_at_micros: record.header.recorded_at,
                        event_id: record.header.event_id,
                    });
                }
            }
            DomainEvent::ObjectionResolved(event) => {
                if let Some(objection) = objections.get_mut(&event.objection_id) {
                    objection.version += 1;
                    objection.status = event.status;
                    objection.resolutions.push(ObjectionResolutionReadModel {
                        status: event.status,
                        resolved_by: event.resolved_by,
                        known_reason: event.known_reason.clone(),
                        review_event_id: event.review_event_id,
                        recorded_at_micros: record.header.recorded_at,
                        event_id: record.header.event_id,
                    });
                }
            }
            _ => {}
        }
    }
    objections.into_values().collect()
}
pub(crate) fn domain_error(error: impl core::fmt::Display) -> WorkbenchError {
    WorkbenchError::Invalid(error.to_string())
}
fn blob_error(error: BlobStoreError) -> WorkbenchError {
    match error {
        BlobStoreError::Missing(_) => WorkbenchError::Invalid(
            "The uploaded original is missing; upload the file again".into(),
        ),
        BlobStoreError::Integrity(_) => WorkbenchError::Invalid(
            "The uploaded original does not match its digest; upload the file again".into(),
        ),
        BlobStoreError::Storage(_) => WorkbenchError::Unavailable,
    }
}
/// The user-facing name of a channel's originals.
fn channel_label(channel: InputChannel) -> &'static str {
    match channel {
        InputChannel::Pdf => "PDF",
        InputChannel::Docx => "DOCX",
        InputChannel::Image => "image",
    }
}

/// Refusal of a file that is not an original of `channel`.
fn not_channel(channel: InputChannel) -> WorkbenchError {
    WorkbenchError::Invalid(match channel {
        InputChannel::Image => "The file is not a PNG, JPEG or WebP image".into(),
        _ => format!("The file is not a {}", channel_label(channel)),
    })
}

/// Refusal of a new version whose file leaves the material's channel.
fn choose_channel(channel: InputChannel) -> WorkbenchError {
    WorkbenchError::Invalid(match channel {
        InputChannel::Image => "Choose a .png, .jpg or .webp file".into(),
        _ => format!(
            "Choose a .{} file",
            channel_label(channel).to_ascii_lowercase()
        ),
    })
}

/// Verifies an uploaded original before commit (AD-12): the declared media
/// type is the one the filename names, the bytes exist, match the reference,
/// fit the channel's versioned input budget and carry that media type's
/// signature. Returns the verified bytes.
async fn verified_original(
    blobs: &dyn BlobStorePort,
    channel: InputChannel,
    named_media_type: &'static str,
    upload: &MaterialAttachmentWire,
) -> Result<Vec<u8>, WorkbenchError> {
    if upload.media_type != named_media_type {
        return Err(not_channel(channel));
    }
    let budget = crate::input_budget::input_budget();
    let max_bytes = match channel {
        InputChannel::Pdf => budget.pdf.max_bytes,
        InputChannel::Docx => budget.docx.max_bytes,
        InputChannel::Image => budget.image.max_bytes,
    };
    if upload.blob.size_bytes > max_bytes {
        return Err(WorkbenchError::Invalid(format!(
            "The {} exceeds the input size limit",
            channel_label(channel)
        )));
    }
    let bytes = blobs.get(&upload.blob).await.map_err(blob_error)?;
    if crate::signature_media_type(&bytes) != Some(named_media_type) {
        return Err(not_channel(channel));
    }
    Ok(bytes)
}

/// The body of an image version (entry 6): the contributor's interpretation
/// under a `[region: <position>]` marker line, as extractions carry `[page N]`
/// and `[paragraph N]`. Only an image takes an interpretation and position;
/// for any other channel (`None` is Markdown) both must be absent.
fn interpreted_body(
    channel: Option<InputChannel>,
    interpretation: Option<String>,
    position: Option<String>,
) -> Result<Option<String>, WorkbenchError> {
    if channel != Some(InputChannel::Image) {
        if interpretation.is_some() || position.is_some() {
            return Err(WorkbenchError::Invalid(
                "Only an image takes an interpretation and position".into(),
            ));
        }
        return Ok(None);
    }
    let interpretation = interpretation.as_deref().map_or("", str::trim);
    let position = position.as_deref().map_or("", str::trim);
    if interpretation.is_empty() || position.is_empty() {
        return Err(WorkbenchError::Invalid(
            "Enter the interpretation and its position in the image".into(),
        ));
    }
    let budget = &crate::input_budget::input_budget().image;
    for (name, text, limit) in [
        (
            "interpretation",
            interpretation,
            budget.max_interpretation_chars,
        ),
        ("position", position, budget.max_position_chars),
    ] {
        let limit_chars = usize::try_from(limit).unwrap_or(usize::MAX);
        if text.chars().nth(limit_chars).is_some() {
            return Err(WorkbenchError::Invalid(format!(
                "The {name} exceeds {limit} characters"
            )));
        }
    }
    if position.contains(['\n', '\r']) {
        return Err(WorkbenchError::Invalid(
            "Enter the position on one line".into(),
        ));
    }
    Ok(Some(format!("[region: {position}]\n\n{interpretation}")))
}

/// Marker lines of an offline record's body blocks, as images carry
/// `[region: …]` and extractions `[page N]` and `[paragraph N]`.
const QUOTE_MARKER: &str = "[quote]";
const INTERPRETATION_MARKER: &str = "[interpretation]";
const MISSING_MARKER: &str = "[missing record]";

/// Validates an offline record (entry 7) and returns its kind, participation
/// context and version body. A direct record takes a quote and optionally the
/// recorder's interpretation, an explanation only the interpretation, a
/// missing record only its reason; every kind names who took part. The body
/// holds a `[quote]`, `[interpretation]` or `[missing record]` block per field.
fn offline_record(
    record: OfflineRecordWire,
) -> Result<(OfflineKind, String, String), WorkbenchError> {
    let invalid = |reason: &str| Err(WorkbenchError::Invalid(reason.into()));
    let kind = match record.kind.as_str() {
        "Record" => OfflineKind::Record,
        "Explanation" => OfflineKind::Explanation,
        "Missing" => OfflineKind::Missing,
        _ => return invalid("Choose the kind of offline record"),
    };
    let context = record.participation_context.trim().to_owned();
    let quote = trimmed_text(record.quote);
    let interpretation = trimmed_text(record.interpretation);
    let reason = trimmed_text(record.reason);
    if context.is_empty() {
        return invalid("Enter who took part and in which role");
    }
    let body = offline_blocks(kind, Some(&context), quote, interpretation, reason)?;
    Ok((kind, context, body))
}

fn trimmed_text(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

/// The corrected body of a direct record or recorder explanation (a new
/// version of the same material): the quote travels in `body` and the
/// recorder's interpretation beside it, under the same blocks and limits as
/// the registration. The participation context is the registration's.
fn offline_correction(
    kind: OfflineKind,
    quote: &str,
    interpretation: Option<String>,
) -> Result<String, WorkbenchError> {
    let quote = trimmed_text(Some(quote.to_owned()));
    offline_blocks(kind, None, quote, trimmed_text(interpretation), None)
}

/// The version body of an offline record: validates the fields of `kind`
/// against its rules and the input budget (and `context`, when it is being
/// registered) and joins them as marked blocks.
fn offline_blocks(
    kind: OfflineKind,
    context: Option<&String>,
    quote: Option<String>,
    interpretation: Option<String>,
    reason: Option<String>,
) -> Result<String, WorkbenchError> {
    let invalid = |reason: &str| Err(WorkbenchError::Invalid(reason.into()));
    match kind {
        OfflineKind::Record if reason.is_some() => {
            return invalid("Only a missing record takes a reason")
        }
        OfflineKind::Record if quote.is_none() => {
            return invalid("Enter the direct quote of the record")
        }
        OfflineKind::Explanation if quote.is_some() => {
            return invalid("A recorder explanation has no direct quote; choose a direct record")
        }
        OfflineKind::Explanation if reason.is_some() => {
            return invalid("Only a missing record takes a reason")
        }
        OfflineKind::Explanation if interpretation.is_none() => {
            return invalid("Enter the recorder's interpretation")
        }
        OfflineKind::Missing if quote.is_some() || interpretation.is_some() => {
            return invalid("A missing record has no quote or interpretation")
        }
        OfflineKind::Missing if reason.is_none() => return invalid("Enter why no record exists"),
        _ => {}
    }
    let budget = &crate::input_budget::input_budget().offline;
    for (name, value, limit) in [
        ("participation context", context, budget.max_context_chars),
        ("quote", quote.as_ref(), budget.max_quote_chars),
        (
            "interpretation",
            interpretation.as_ref(),
            budget.max_interpretation_chars,
        ),
        ("reason", reason.as_ref(), budget.max_reason_chars),
    ] {
        let Some(value) = value else {
            continue;
        };
        let limit_chars = usize::try_from(limit).unwrap_or(usize::MAX);
        if value.chars().nth(limit_chars).is_some() {
            return Err(WorkbenchError::Invalid(format!(
                "The {name} exceeds {limit} characters"
            )));
        }
        // A marker line inside a field would split its block on display.
        if value.lines().any(|line| {
            matches!(
                line.trim(),
                QUOTE_MARKER | INTERPRETATION_MARKER | MISSING_MARKER
            )
        }) {
            return Err(WorkbenchError::Invalid(format!(
                "The {name} must not contain a [quote], [interpretation] or [missing record] line"
            )));
        }
    }
    let blocks: Vec<String> = [
        (QUOTE_MARKER, quote),
        (INTERPRETATION_MARKER, interpretation),
        (MISSING_MARKER, reason),
    ]
    .into_iter()
    .filter_map(|(marker, value)| value.map(|value| format!("{marker}\n{value}")))
    .collect();
    Ok(blocks.join("\n\n"))
}

/// The original attached to a corrected offline record: kept as the record's
/// scan and never extracted. An image stays a contributor's reading, as any
/// image does; its text is the record's own blocks.
fn recorded_scan(
    channel: InputChannel,
    media_type: &'static str,
    blob: BlobRef,
) -> MaterialAttachment {
    MaterialAttachment {
        channel,
        blob,
        media_type: media_type.into(),
        extraction: ExtractionState::Unconfirmed,
        extraction_issue: (channel == InputChannel::Image)
            .then_some(crate::ExtractionIssue::ContributorInterpretation),
    }
}

/// Records a verified original. An image keeps its contributor's
/// interpretation as the body and stays unconfirmed for good; it never reaches
/// the extraction port. A PDF or DOCX is extracted (entry 5): a clean
/// extraction becomes the version body; anything else leaves the version
/// 'Extraction unconfirmed' with its reason and an empty body, never failing
/// the command.
async fn recorded_original(
    extraction: &dyn ExtractionPort,
    channel: InputChannel,
    media_type: &'static str,
    blob: BlobRef,
    bytes: Vec<u8>,
    interpreted: Option<String>,
) -> (MaterialAttachment, String) {
    let (state, issue, body) = match interpreted {
        Some(body) => (
            ExtractionState::Unconfirmed,
            Some(crate::ExtractionIssue::ContributorInterpretation),
            body,
        ),
        None => match extraction
            .extract(channel, bytes, crate::input_budget::input_budget())
            .await
        {
            ExtractionOutcome::Extracted { text } if !text.trim().is_empty() => {
                (ExtractionState::Extracted, None, text)
            }
            ExtractionOutcome::Extracted { .. } => (
                ExtractionState::Unconfirmed,
                Some(crate::ExtractionIssue::NoText),
                String::new(),
            ),
            ExtractionOutcome::Unconfirmed { reason } => {
                (ExtractionState::Unconfirmed, Some(reason), String::new())
            }
        },
    };
    (
        MaterialAttachment {
            channel,
            blob,
            media_type: media_type.into(),
            extraction: state,
            extraction_issue: issue,
        },
        body,
    )
}

/// AD-12 pre-check: the upload's reservation must still be reserved, unexpired
/// and belong to this principal and topic, so a stale upload is answered with
/// a re-upload prompt instead of a generic conflict. The commit's conditional
/// transition stays the guard against a cleanup claim racing this check.
async fn active_reservation(
    content: &dyn ContentStorePort,
    clock: &dyn ClockPort,
    blob: &BlobRef,
    principal_id: Uuid,
    topic_id: Uuid,
) -> Result<(), WorkbenchError> {
    let active = content
        .reservation(&blob.key)
        .await?
        .is_some_and(|reservation| {
            reservation.state == ReservationState::Reserved
                && reservation.expires_at_micros > clock.now_micros()
                && reservation.principal_id == principal_id
                && reservation.topic_id == topic_id
        });
    if active {
        Ok(())
    } else {
        Err(WorkbenchError::Invalid(
            "The uploaded original expired; upload the file again".into(),
        ))
    }
}

/// AD-2 idempotency digest of a workbench command. An attachment registration
/// or revision names its upload by file digest and size, never by blob key,
/// so a retry that re-uploaded the same file under a new key replays the
/// original result and `BlobRef`; the unused upload is reclaimed after it
/// expires.
pub(super) fn request_digest(request: &WorkbenchCommandWire) -> Result<[u8; 32], WorkbenchError> {
    let keyless;
    let subject = match &request.action {
        WorkbenchActionWire::RegisterMaterial {
            attachment: Some(_),
            ..
        }
        | WorkbenchActionWire::ReviseMaterial {
            attachment: Some(_),
            ..
        } => {
            let mut copy = request.clone();
            if let WorkbenchActionWire::RegisterMaterial {
                attachment: Some(attachment),
                ..
            }
            | WorkbenchActionWire::ReviseMaterial {
                attachment: Some(attachment),
                ..
            } = &mut copy.action
            {
                attachment.blob.key = BlobKey(Uuid::nil());
            }
            keyless = copy;
            &keyless
        }
        _ => request,
    };
    Ok(
        Sha256::digest(serde_json::to_vec(subject).map_err(|_| WorkbenchError::Unavailable)?)
            .into(),
    )
}

/// The ports one workbench command reads, stores and commits through.
#[derive(Clone)]
pub struct WorkbenchCommandPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: Arc<dyn WorkbenchReadPort>,
    pub access: Arc<dyn AccessReadPort>,
    pub blobs: &'a dyn BlobStorePort,
    pub content_store: &'a dyn ContentStorePort,
    pub extraction: &'a dyn ExtractionPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

/// Executes one authenticated command. The receipt is checked before reading mutable state.
/// A claim draft adoption is refused here: it needs the private session reader of
/// [`handle_workbench_with_adoption`], and never falls back to a plain claim.
pub async fn handle_workbench(
    ports: WorkbenchCommandPorts<'_>,
    principal: &Principal,
    request: WorkbenchCommandWire,
) -> Result<WorkbenchResultWire, WorkbenchError> {
    handle_workbench_routed(ports, None, principal, request).await
}

/// [`handle_workbench`] for the production server, which also supplies the
/// private AI session reader an explicit claim draft adoption is verified with.
/// Without one, an adoption is `Unavailable`; it never becomes a plain claim.
pub async fn handle_workbench_with_adoption(
    ports: WorkbenchCommandPorts<'_>,
    session_reader: Option<&dyn AiSessionReadPort>,
    principal: &Principal,
    request: WorkbenchCommandWire,
) -> Result<WorkbenchResultWire, WorkbenchError> {
    handle_workbench_routed(ports, session_reader, principal, request).await
}

async fn handle_workbench_routed(
    ports: WorkbenchCommandPorts<'_>,
    session_reader: Option<&dyn AiSessionReadPort>,
    principal: &Principal,
    request: WorkbenchCommandWire,
) -> Result<WorkbenchResultWire, WorkbenchError> {
    let command_type = match &request.action {
        WorkbenchActionWire::RevisePurpose { .. } => "RevisePurpose",
        WorkbenchActionWire::ReviseProfile { .. } => "ReviseProfile",
        WorkbenchActionWire::ProposeInvariant { .. } => "ProposeInvariant",
        WorkbenchActionWire::ReviseInvariant { .. } => "ReviseInvariant",
        WorkbenchActionWire::RegisterMaterial { .. } => "RegisterMaterial",
        WorkbenchActionWire::ReviseMaterial { .. } => "ReviseMaterial",
        WorkbenchActionWire::WithdrawMaterial { .. } => "WithdrawMaterial",
        WorkbenchActionWire::RequestMaterialDeletion { .. } => "RequestMaterialDeletion",
        WorkbenchActionWire::ReportMaterialAccessLost { .. } => "ReportMaterialAccessLost",
        WorkbenchActionWire::RecordClaim { .. } => "RecordClaim",
        WorkbenchActionWire::AdoptClaimDraft { .. } => "AdoptClaimDraft",
        WorkbenchActionWire::ReviewClaim { .. } => "ReviewClaim",
        WorkbenchActionWire::RelateClaim { .. } => "RelateClaim",
        WorkbenchActionWire::RaiseObjection { .. } => "RaiseObjection",
        WorkbenchActionWire::MaintainObjection { .. } => "MaintainObjection",
        WorkbenchActionWire::ResolveObjection { .. } => "ResolveObjection",
    };
    let topic_id = request.topic_id;
    type Outcome<'a> = Pin<
        Box<dyn Future<Output = Result<(WorkbenchResultWire, bool), WorkbenchError>> + Send + 'a>,
    >;
    let outcome: Outcome<'_> = if matches!(
        request.action,
        WorkbenchActionWire::RequestMaterialDeletion { .. }
    ) {
        Box::pin(super::material_deletion::handle_material_deletion(
            ports,
            principal,
            request,
            command_type,
        ))
    } else {
        Box::pin(handle_workbench_inner(
            ports,
            session_reader,
            principal,
            request,
            command_type,
        ))
    };
    super::observe::command("workbench", command_type, topic_id, outcome).await
}

async fn handle_workbench_inner(
    ports: WorkbenchCommandPorts<'_>,
    session_reader: Option<&dyn AiSessionReadPort>,
    principal: &Principal,
    request: WorkbenchCommandWire,
    command_type: &'static str,
) -> Result<(WorkbenchResultWire, bool), WorkbenchError> {
    let WorkbenchCommandPorts {
        commit,
        reads,
        access,
        blobs,
        content_store,
        extraction,
        ids,
        clock,
    } = ports;
    use ideapot_domain::{claim, source, topic};
    if matches!(request.action, WorkbenchActionWire::AdoptClaimDraft { .. })
        && principal.actor.kind != ideapot_kernel::hashchain::ActorKind::Human
    {
        return Err(WorkbenchError::Invalid(
            "Only a person can adopt a claim draft".into(),
        ));
    }
    let principal_id = principal
        .actor
        .id
        .parse::<Uuid>()
        .map_err(|_| WorkbenchError::NotFound)?;
    let digest = request_digest(&request)?;
    let key = IdempotencyKey {
        principal_id,
        command_type: command_type.into(),
        scope_marker: request.topic_id.to_string(),
        key: request.command_id,
    };
    let _guard = commit.acquire_command_guard(&key).await?;
    let authorization = AccessService::new(access)
        .topic_access(principal_id, request.topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !authorization.allowed {
        return Err(WorkbenchError::NotFound);
    }
    if let Some(receipt) = commit.lookup_idempotent(&key, digest).await? {
        let mut result: WorkbenchResultWire = serde_json::from_slice(&receipt.result_bytes)
            .map_err(|_| WorkbenchError::Unavailable)?;
        result.cursor = receipt
            .cursor_tokens
            .into_iter()
            .last()
            .ok_or(WorkbenchError::Unavailable)?;
        return Ok((result, true));
    }
    let snapshot = reads
        .workbench_snapshot(request.topic_id)
        .await?
        .ok_or(WorkbenchError::NotFound)?;
    if !AccessService::<dyn AccessReadPort>::topic_decision(principal_id, &snapshot.access).allowed
    {
        return Err(WorkbenchError::NotFound);
    }
    let fold = Fold::from_snapshot(&snapshot);
    let allowed = allowed_materials(principal_id, &snapshot, &fold);
    let mut expected = BTreeMap::from([(request.topic_id, snapshot.access.facts.version)]);
    // The explicit adoption of a private claim draft: the server verifies the
    // owner's exact proposal and its inputs, then records it as an ordinary
    // human claim whose ledger event carries the private origin.
    let mut proposal_origin = None;
    let action = match request.action {
        WorkbenchActionWire::AdoptClaimDraft {
            session_id,
            proposal_id,
            claim,
        } => {
            let reader = session_reader.ok_or(WorkbenchError::Unavailable)?;
            let (origin, pins) = super::claim_drafts::claim_draft_adoption_origin(
                reader,
                principal_id,
                &snapshot,
                &fold,
                session_id,
                proposal_id,
            )
            .await?;
            expected.extend(pins);
            proposal_origin = Some(origin);
            WorkbenchActionWire::RecordClaim {
                body: claim.body,
                form: claim.form,
                state: claim.state,
                evidence: claim.evidence,
                condition: claim.condition,
                scope: claim.scope,
                review_result: claim.review_result,
                interprets: claim.interprets,
            }
        }
        other => other,
    };
    let mut writes = Vec::new();
    let mut attachment_writes = Vec::new();
    let mut additional_events = Vec::new();
    let mut topic_state = topic::TopicWorkbenchState::default();
    for recorded in snapshot
        .events
        .iter()
        .filter(|recorded| recorded.header.stream_id == request.topic_id)
    {
        topic::evolve_workbench(&mut topic_state, &recorded.event);
    }
    let source_event_id = ids.next_event_id();
    let mut corrected_claim = None;
    let mut objection_command = false;
    // Story 5.4: the five commands that can change a decision premise chain
    // judge it on the s1 graph and declare what they read, whether or not
    // they trigger.
    let premise_graph = matches!(
        action,
        WorkbenchActionWire::ReviewClaim { .. }
            | WorkbenchActionWire::ResolveObjection { .. }
            | WorkbenchActionWire::ReviseMaterial { .. }
            | WorkbenchActionWire::WithdrawMaterial { .. }
            | WorkbenchActionWire::ReportMaterialAccessLost { .. }
    )
    .then(|| super::premise::premise_graph(&snapshot));
    let premise_claims = premise_graph
        .as_ref()
        .map(crate::PremiseGraph::target_claims)
        .unwrap_or_default();
    let mut premise_source = None;
    let (target_id, event) = match action {
        WorkbenchActionWire::RevisePurpose {
            purpose_version,
            purpose,
            reason,
        } => {
            required(&purpose, "Purpose is required")?;
            required(&reason, "A change reason is required")?;
            let previous = fold.purpose.as_ref().ok_or(WorkbenchError::NotFound)?;
            if previous.version != purpose_version {
                return Err(WorkbenchError::Conflict);
            }
            let reference = ContentRef {
                content_id: previous.content_id,
                version: previous
                    .version
                    .checked_add(1)
                    .ok_or(WorkbenchError::Conflict)?,
            };
            writes.push(ContentWrite {
                reference: reference.clone(),
                body: purpose,
            });
            let reason = content(&mut writes, ids, reason);
            let event = topic::decide_purpose(
                &topic_state,
                topic::RevisePurpose {
                    topic_id: request.topic_id,
                    purpose: reference,
                    reason,
                    revised_by: principal_id,
                },
            )
            .map_err(domain_error)?;
            (request.topic_id, DomainEvent::TopicPurposeRevised(event))
        }
        WorkbenchActionWire::ReviseProfile {
            profile_version,
            requirements,
            constraints,
            desired_outputs,
            product_owner,
            reason,
        } => {
            required(&reason, "A change reason is required")?;
            if fold.profile_history.len() as u64 != profile_version {
                return Err(WorkbenchError::Conflict);
            }
            // The owner is named as the screen shows them: the current owner
            // by their displayed name (so edits that keep the owner never need
            // membership), anyone else by handle among the current members.
            let current_owner = topic_state.product_owner.ok_or(WorkbenchError::NotFound)?;
            let owner = if super::member_name(&snapshot, current_owner) == product_owner {
                current_owner
            } else {
                snapshot
                    .access
                    .facts
                    .members
                    .iter()
                    .copied()
                    .find(|member| {
                        snapshot
                            .handles
                            .get(member)
                            .is_some_and(|name| *name == product_owner)
                    })
                    .ok_or_else(|| {
                        WorkbenchError::Invalid(
                            "The product owner must be a current topic member".into(),
                        )
                    })?
            };
            let previous = topic_state.profile.as_ref();
            let mut next = |current: Option<&ContentRef>, body: String| {
                let reference = match current {
                    Some(current) => ContentRef {
                        content_id: current.content_id,
                        version: current
                            .version
                            .checked_add(1)
                            .ok_or(WorkbenchError::Conflict)?,
                    },
                    None => ContentRef {
                        content_id: ids.next_uuid(),
                        version: 1,
                    },
                };
                writes.push(ContentWrite {
                    reference: reference.clone(),
                    body,
                });
                Ok::<_, WorkbenchError>(reference)
            };
            let requirements = next(previous.map(|p| &p.requirements), requirements)?;
            let constraints = next(previous.map(|p| &p.constraints), constraints)?;
            let desired_outputs = next(previous.map(|p| &p.desired_outputs), desired_outputs)?;
            let reason = content(&mut writes, ids, reason);
            let event = topic::decide_profile(
                &topic_state,
                &snapshot.access.facts.members,
                topic::ReviseProfile {
                    topic_id: request.topic_id,
                    requirements,
                    constraints,
                    desired_outputs,
                    product_owner: owner,
                    reason,
                    revised_by: principal_id,
                },
            )
            .map_err(domain_error)?;
            (request.topic_id, DomainEvent::TopicProfileRevised(event))
        }
        WorkbenchActionWire::ProposeInvariant {
            statement,
            source,
            applicability,
        } => {
            required(&statement, "Invariant statement is required")?;
            required(&source, "Invariant source is required")?;
            required(&applicability, "Invariant applicability is required")?;
            let invariant_id = ids.next_uuid();
            let event = topic::decide_propose_invariant(
                &topic_state,
                topic::ProposeInvariant {
                    topic_id: request.topic_id,
                    invariant_id,
                    statement: content(&mut writes, ids, statement),
                    source: content(&mut writes, ids, source),
                    applicability: content(&mut writes, ids, applicability),
                    proposed_by: principal_id,
                },
            )
            .map_err(domain_error)?;
            (request.topic_id, DomainEvent::TopicInvariantProposed(event))
        }
        WorkbenchActionWire::ReviseInvariant {
            invariant_id,
            version,
            statement,
            source,
            applicability,
            reason,
        } => {
            let invariant = fold
                .invariants
                .get(&invariant_id)
                .ok_or(WorkbenchError::NotFound)?;
            if invariant.version != version {
                return Err(WorkbenchError::Conflict);
            }
            required(&statement, "Invariant statement is required")?;
            required(&source, "Invariant source is required")?;
            required(&applicability, "Invariant applicability is required")?;
            required(&reason, "A change reason is required")?;
            let event = topic::decide_revise_invariant(
                &topic_state,
                topic::ReviseInvariant {
                    topic_id: request.topic_id,
                    invariant_id,
                    statement: content(&mut writes, ids, statement),
                    source: content(&mut writes, ids, source),
                    applicability: content(&mut writes, ids, applicability),
                    reason: content(&mut writes, ids, reason),
                    revised_by: principal_id,
                },
            )
            .map_err(domain_error)?;
            (request.topic_id, DomainEvent::TopicInvariantRevised(event))
        }
        WorkbenchActionWire::RegisterMaterial {
            filename,
            title,
            body,
            audience,
            original_location,
            source_revision,
            authored_at_micros,
            attachment,
            interpretation,
            position,
            offline,
        } => {
            let (upload, interpreted, body, offline) = match offline {
                // An offline record has no file; an original is registered
                // through its own channel.
                Some(record) => {
                    if attachment.is_some()
                        || !filename.is_empty()
                        || !body.is_empty()
                        || interpretation.is_some()
                        || position.is_some()
                    {
                        return Err(WorkbenchError::Invalid(
                            "An offline record takes no file; register the original separately"
                                .into(),
                        ));
                    }
                    let (kind, context, body) = offline_record(record)?;
                    (None, None, body, Some((kind, context)))
                }
                None => {
                    let kind = crate::original_kind(&filename);
                    if kind.is_none() && !filename.to_ascii_lowercase().ends_with(".md") {
                        return Err(WorkbenchError::Invalid(
                            "Choose a .md, .pdf, .docx, .png, .jpg or .webp file".into(),
                        ));
                    }
                    let upload = match (kind, attachment) {
                        (Some(kind), Some(upload)) => Some((kind, upload)),
                        (Some((channel, _)), None) => {
                            return Err(WorkbenchError::Invalid(format!(
                                "Upload the {} original before registering",
                                channel_label(channel)
                            )))
                        }
                        (None, Some(_)) => return Err(WorkbenchError::Invalid(
                            "Choose a .pdf, .docx, .png, .jpg or .webp file for an uploaded original"
                                .into(),
                        )),
                        (None, None) => {
                            required(&body, "The Markdown file must not be empty")?;
                            None
                        }
                    };
                    let interpreted = interpreted_body(
                        kind.map(|(channel, _)| channel),
                        interpretation,
                        position,
                    )?;
                    (upload, interpreted, body, None)
                }
            };
            required(&title, "Material title is required")?;
            let audience = match audience.as_str() {
                "Topic members" => MaterialAudience::TopicMembers,
                "Only me" => MaterialAudience::Registrant,
                _ => {
                    return Err(WorkbenchError::Invalid(
                        "Choose who can access this material".into(),
                    ))
                }
            };
            let (attachment, body) = match upload {
                Some(((channel, media_type), upload)) => {
                    let bytes = verified_original(blobs, channel, media_type, &upload).await?;
                    active_reservation(
                        content_store,
                        clock,
                        &upload.blob,
                        principal_id,
                        request.topic_id,
                    )
                    .await?;
                    let (attachment, body) = recorded_original(
                        extraction,
                        channel,
                        media_type,
                        upload.blob,
                        bytes,
                        interpreted,
                    )
                    .await;
                    (Some(attachment), body)
                }
                None => (None, body),
            };
            let material_id = ids.next_uuid();
            expected.insert(material_id, 0);
            if let Some(attachment) = &attachment {
                attachment_writes.push(AttachmentWrite {
                    material_id,
                    version: 1,
                    topic_id: request.topic_id,
                    attachment: attachment.clone(),
                });
            }
            let event = source::decide(
                &source::MaterialState::default(),
                source::RegisterMaterial {
                    material_id,
                    topic_id: request.topic_id,
                    title: content(&mut writes, ids, title),
                    // An original's body is its position-marked extraction,
                    // empty while the extraction is unconfirmed, or an image's
                    // region-marked contributor interpretation; an offline
                    // record's body is its quote, interpretation or missing
                    // reason blocks.
                    body: content(&mut writes, ids, body),
                    original_location: optional_content(&mut writes, ids, original_location),
                    source_revision: optional_content(&mut writes, ids, source_revision),
                    authored_at_micros,
                    audience,
                    registered_by: principal_id,
                    attachment,
                    offline: offline.map(|(kind, context)| OfflineRecord {
                        kind,
                        participation_context: content(&mut writes, ids, context),
                    }),
                    connector: None,
                },
            )
            .map_err(domain_error)?;
            (material_id, DomainEvent::MaterialRegistered(event))
        }
        WorkbenchActionWire::ReviseMaterial {
            material_id,
            version,
            filename,
            body,
            reason,
            attachment,
            interpretation,
            position,
        } => {
            let material = fold
                .materials
                .get(&material_id)
                .ok_or(WorkbenchError::NotFound)?;
            if !allowed.contains(&material_id) {
                return Err(WorkbenchError::NotFound);
            }
            if material.malformed() {
                return Err(WorkbenchError::Unavailable);
            }
            if material.text_blocked() {
                return Err(WorkbenchError::NotFound);
            }
            if material.withdrawal.is_some() {
                return Err(domain_error(source::SourceError::Withdrawn));
            }
            if material.registration.connector.is_some() {
                return Err(domain_error(source::SourceError::ConnectorRevision));
            }
            let offline_kind = material
                .registration
                .offline
                .as_ref()
                .map(|record| record.kind);
            if offline_kind == Some(OfflineKind::Missing) {
                return Err(domain_error(source::SourceError::MissingRecordRevision));
            }
            if material.registration.registered_by != principal_id {
                return Err(WorkbenchError::Invalid(
                    "Only the registrant can register a new version of material".into(),
                ));
            }
            if material.registration.audience == MaterialAudience::Registrant
                && material_actively_shared(&snapshot, material_id)
            {
                return Err(WorkbenchError::Invalid(
                    "Stop sharing this material before revising it".into(),
                ));
            }
            if material.version != version {
                return Err(WorkbenchError::Conflict);
            }
            // A new version keeps the material's channel: Markdown stays
            // Markdown, an original is replaced by one of the same channel.
            // A corrected offline record keeps its text blocks and may carry
            // its original (a scan, a photo) of any channel.
            let current = material.current_attachment().map(|a| a.channel);
            let kind = crate::original_kind(&filename);
            let mut offline_body = None;
            let upload = match (offline_kind, current) {
                (Some(offline), _) => {
                    if position.is_some() {
                        return Err(WorkbenchError::Invalid(
                            "Only an image takes an interpretation and position".into(),
                        ));
                    }
                    offline_body =
                        Some(offline_correction(offline, &body, interpretation.clone())?);
                    match (kind, attachment) {
                        (Some((channel, media_type)), Some(upload)) => {
                            Some((channel, media_type, upload))
                        }
                        (Some((channel, _)), None) => {
                            return Err(WorkbenchError::Invalid(format!(
                                "Upload the {} original before registering",
                                channel_label(channel)
                            )))
                        }
                        (None, Some(_)) => {
                            return Err(WorkbenchError::Invalid(
                                "Choose a .pdf, .docx, .png, .jpg or .webp file for an uploaded original"
                                    .into(),
                            ))
                        }
                        (None, None) => None,
                    }
                }
                (None, None) => {
                    if kind.is_some()
                        || !filename.to_ascii_lowercase().ends_with(".md")
                        || attachment.is_some()
                    {
                        return Err(WorkbenchError::Invalid("Choose a .md file".into()));
                    }
                    required(&body, "The Markdown file must not be empty")?;
                    None
                }
                (None, Some(channel)) => {
                    let Some((_, media_type)) = kind.filter(|(named, _)| *named == channel) else {
                        return Err(choose_channel(channel));
                    };
                    let upload = attachment.ok_or_else(|| {
                        WorkbenchError::Invalid(format!(
                            "Upload the {} original before registering",
                            channel_label(channel)
                        ))
                    })?;
                    Some((channel, media_type, upload))
                }
            };
            let interpreted = if offline_kind.is_some() {
                None
            } else {
                interpreted_body(current, interpretation, position)?
            };
            required(&reason, "Reason for new version is required")?;
            let (attachment, body) = match upload {
                Some((channel, media_type, upload)) => {
                    let bytes = verified_original(blobs, channel, media_type, &upload).await?;
                    active_reservation(
                        content_store,
                        clock,
                        &upload.blob,
                        principal_id,
                        request.topic_id,
                    )
                    .await?;
                    if let Some(blocks) = offline_body {
                        (
                            Some(recorded_scan(channel, media_type, upload.blob)),
                            blocks,
                        )
                    } else {
                        let (attachment, body) = recorded_original(
                            extraction,
                            channel,
                            media_type,
                            upload.blob,
                            bytes,
                            interpreted,
                        )
                        .await;
                        (Some(attachment), body)
                    }
                }
                None => (None, offline_body.unwrap_or(body)),
            };
            let mut state = source::MaterialState::default();
            for recorded in snapshot
                .events
                .iter()
                .filter(|recorded| recorded.header.stream_id == material_id)
            {
                source::evolve(&mut state, &recorded.event);
            }
            let revised = source::decide_revise_material(
                &state,
                source::ReviseMaterial {
                    material_id,
                    topic_id: request.topic_id,
                    version,
                    body: content(&mut writes, ids, body),
                    reason: content(&mut writes, ids, reason),
                    revised_by: principal_id,
                    attachment: attachment.clone(),
                    connector: None,
                },
            )
            .map_err(domain_error)?;
            if let Some(attachment) = attachment {
                attachment_writes.push(AttachmentWrite {
                    material_id,
                    version: revised.version,
                    topic_id: request.topic_id,
                    attachment,
                });
            }
            expected.insert(
                material_id,
                fold.versions.get(&material_id).copied().unwrap_or_default(),
            );
            premise_source = Some(super::premise::PremiseSource::Material {
                material_id,
                audience: material.registration.audience,
            });
            (material_id, DomainEvent::MaterialRevised(revised))
        }
        WorkbenchActionWire::WithdrawMaterial {
            material_id,
            reason,
        }
        | WorkbenchActionWire::ReportMaterialAccessLost {
            material_id,
            reason,
        } => {
            if !allowed.contains(&material_id) {
                return Err(WorkbenchError::NotFound);
            }
            // A reader who cannot open a requested text is refused like an
            // unknown id; the registrant keeps reporting access loss and
            // withdrawing, each its own fact that neither lifts nor adds to
            // the deletion request.
            if fold.materials.get(&material_id).is_some_and(|material| {
                material.text_blocked() && material.registration.registered_by != principal_id
            }) {
                return Err(WorkbenchError::NotFound);
            }
            if fold
                .materials
                .get(&material_id)
                .is_some_and(MaterialRefs::malformed)
            {
                return Err(WorkbenchError::Unavailable);
            }
            required(&reason, "A reason is required")?;
            let mut state = source::MaterialState::default();
            for recorded in snapshot
                .events
                .iter()
                .filter(|recorded| recorded.header.stream_id == material_id)
            {
                source::evolve(&mut state, &recorded.event);
            }
            let reason = content(&mut writes, ids, reason);
            let event = if command_type == "WithdrawMaterial" {
                DomainEvent::MaterialWithdrawn(
                    source::decide_withdraw_material(
                        &state,
                        source::WithdrawMaterial {
                            material_id,
                            topic_id: request.topic_id,
                            withdrawn_by: principal_id,
                            reason,
                        },
                    )
                    .map_err(domain_error)?,
                )
            } else {
                DomainEvent::MaterialAccessLost(
                    source::decide_report_access_lost(
                        &state,
                        source::ReportMaterialAccessLost {
                            material_id,
                            topic_id: request.topic_id,
                            reported_by: principal_id,
                            reason,
                        },
                    )
                    .map_err(domain_error)?,
                )
            };
            expected.insert(
                material_id,
                fold.versions.get(&material_id).copied().unwrap_or_default(),
            );
            premise_source = Some(super::premise::PremiseSource::Material {
                material_id,
                audience: fold
                    .materials
                    .get(&material_id)
                    .ok_or(WorkbenchError::NotFound)?
                    .registration
                    .audience,
            });
            (material_id, event)
        }
        WorkbenchActionWire::RecordClaim {
            body,
            form,
            state,
            evidence,
            condition,
            scope,
            review_result,
            interprets,
        } => {
            required(&body, "Claim body is required")?;
            let form = parse_form(&form)?;
            let state = parse_state(&state)?;
            if state == EpistemicState::ConditionalAssumption
                && condition
                    .as_ref()
                    .is_none_or(|condition| condition.trim().is_empty())
            {
                return Err(WorkbenchError::Invalid(
                    "A confirmation condition is required for a conditional assumption".into(),
                ));
            }
            if state == EpistemicState::VerifiedFact
                && review_result
                    .as_ref()
                    .is_none_or(|result| result.trim().is_empty())
            {
                return Err(WorkbenchError::Invalid(
                    "A review result is required for a verified fact".into(),
                ));
            }
            let evidence = citations(evidence, &allowed, &fold, &mut expected)?;
            let interprets =
                resolve_client_citations(&snapshot, request.topic_id, &interprets, &mut expected)?;
            let claim_id = ids.next_uuid();
            expected.insert(claim_id, 0);
            let event = claim::decide_record(
                &claim::ClaimState::default(),
                claim::RecordClaim {
                    claim_id,
                    topic_id: request.topic_id,
                    body: content(&mut writes, ids, body),
                    form,
                    state,
                    evidence,
                    interprets,
                    condition: optional_content(&mut writes, ids, condition),
                    scope: optional_content(&mut writes, ids, scope),
                    review_result: optional_content(&mut writes, ids, review_result),
                    contributor: principal_id,
                    proposal_origin: proposal_origin.take(),
                },
            )
            .map_err(domain_error)?;
            (claim_id, DomainEvent::ClaimRecorded(event))
        }
        WorkbenchActionWire::ReviewClaim {
            claim_id,
            version,
            condition,
            state,
            evidence,
            result,
            interprets,
        } => {
            let claim = fold.claims.get(&claim_id).ok_or(WorkbenchError::NotFound)?;
            if claim.version != version {
                return Err(WorkbenchError::Conflict);
            }
            required(&result, "A review result is required")?;
            let interprets = interprets
                .as_ref()
                .map(|citations| {
                    resolve_client_citations(&snapshot, request.topic_id, citations, &mut expected)
                })
                .transpose()?;
            let state = parse_state(&state)?;
            expected.insert(
                claim_id,
                fold.versions.get(&claim_id).copied().unwrap_or_default(),
            );
            let mut evidence = citations(evidence, &allowed, &fold, &mut expected)?;
            if state == EpistemicState::VerifiedFact && evidence.is_empty() {
                return Err(WorkbenchError::Invalid(
                    "A verified fact requires readable evidence".into(),
                ));
            }
            for citation in &claim.current.evidence {
                if !allowed.contains(&citation.material_id) {
                    expected.insert(
                        citation.material_id,
                        fold.versions
                            .get(&citation.material_id)
                            .copied()
                            .ok_or(WorkbenchError::NotFound)?,
                    );
                    evidence.push(citation.clone());
                }
            }
            // A review that states no condition keeps the earlier one; the
            // earlier condition text is read only for a chain claim.
            let condition_changed = match condition
                .as_deref()
                .filter(|condition| !condition.trim().is_empty())
            {
                Some(text) if premise_claims.contains(&claim_id) => {
                    let previous = match &claim.current.condition {
                        Some(reference) => Some(
                            content_store
                                .get(reference)
                                .await?
                                .ok_or(WorkbenchError::Unavailable)?,
                        ),
                        None => None,
                    };
                    previous.as_deref() != Some(text)
                }
                _ => false,
            };
            premise_source = Some(super::premise::PremiseSource::Review {
                claim_id,
                state,
                condition_changed,
            });
            let event = claim::decide_review(
                &claim_state(&snapshot, claim_id),
                claim::ReviewClaim {
                    claim_id,
                    topic_id: request.topic_id,
                    state,
                    evidence,
                    interprets,
                    condition: optional_content(&mut writes, ids, condition),
                    result: content(&mut writes, ids, result),
                    reviewer: principal_id,
                },
            )
            .map_err(domain_error)?;
            (claim_id, DomainEvent::ClaimReviewed(event))
        }
        WorkbenchActionWire::RelateClaim {
            claim_id,
            related_claim_id,
            kind,
        } => {
            if !fold.claims.contains_key(&claim_id) || !fold.claims.contains_key(&related_claim_id)
            {
                return Err(WorkbenchError::NotFound);
            }
            let kind = match kind.as_str() {
                "Depends on" => RelationKind::DependsOn,
                "Disputes" => RelationKind::Disputes,
                _ => return Err(WorkbenchError::Invalid("Choose a relation kind".into())),
            };
            for id in [claim_id, related_claim_id] {
                expected.insert(id, fold.versions.get(&id).copied().unwrap_or_default());
            }
            let event = claim::decide_relate(
                &claim_state(&snapshot, claim_id),
                &claim_state(&snapshot, related_claim_id),
                claim::RelateClaim {
                    claim_id,
                    topic_id: request.topic_id,
                    related_claim_id,
                    kind,
                    recorded_by: principal_id,
                },
            )
            .map_err(domain_error)?;
            (claim_id, DomainEvent::ClaimRelated(event))
        }
        WorkbenchActionWire::RaiseObjection {
            claim_id,
            version,
            cited_evidence,
            reason,
        } => {
            objection_command = true;
            let current = fold.claims.get(&claim_id).ok_or(WorkbenchError::NotFound)?;
            if current.version != version {
                return Err(WorkbenchError::Conflict);
            }
            required(&reason, "An objection reason is required")?;
            expected.insert(claim_id, fold.versions[&claim_id]);
            let cited_evidence = cited_evidence
                .map(|citation| {
                    if !allowed.contains(&citation.material_id)
                        || fold
                            .materials
                            .get(&citation.material_id)
                            .is_some_and(MaterialRefs::text_blocked)
                        || !current.current.evidence.iter().any(|current| {
                            current.material_id == citation.material_id
                                && current.version == citation.version
                        })
                    {
                        return Err(WorkbenchError::NotFound);
                    }
                    expected.insert(citation.material_id, fold.versions[&citation.material_id]);
                    Ok(MaterialCitation {
                        material_id: citation.material_id,
                        version: citation.version,
                    })
                })
                .transpose()?;
            let objection_id = ids.next_uuid();
            expected.insert(objection_id, 0);
            let event = claim::decide_raise_objection(
                &claim_state(&snapshot, claim_id),
                claim::ObjectionRaised {
                    schema_version: 1,
                    objection_id,
                    topic_id: request.topic_id,
                    claim_id,
                    claim_version: version,
                    cited_evidence,
                    reason: content(&mut writes, ids, reason),
                    raised_by: principal_id,
                },
            )
            .map_err(domain_error)?;
            (objection_id, DomainEvent::ObjectionRaised(event))
        }
        WorkbenchActionWire::MaintainObjection {
            objection_id,
            version,
            known_reason,
        } => {
            objection_command = true;
            let state = objection_state(&snapshot, objection_id);
            let raised = state.objection.as_ref().ok_or(WorkbenchError::NotFound)?;
            if fold.versions.get(&objection_id).copied() != Some(version) {
                return Err(WorkbenchError::Conflict);
            }
            expected.insert(objection_id, version);
            expected.insert(raised.claim_id, fold.versions[&raised.claim_id]);
            let event = claim::decide_maintain_objection(
                &state,
                claim::ObjectionPositionMaintained {
                    schema_version: 1,
                    objection_id,
                    topic_id: request.topic_id,
                    claim_id: raised.claim_id,
                    member: principal_id,
                    known_reason: optional_content(&mut writes, ids, known_reason),
                },
            )
            .map_err(domain_error)?;
            (
                objection_id,
                DomainEvent::ObjectionPositionMaintained(event),
            )
        }
        WorkbenchActionWire::ResolveObjection {
            objection_id,
            version,
            claim_version,
            status,
            known_reason,
            state,
            evidence,
            condition,
            result,
        } => {
            objection_command = true;
            let objection = objection_state(&snapshot, objection_id);
            let raised = objection
                .objection
                .as_ref()
                .ok_or(WorkbenchError::NotFound)?;
            let claim_id = raised.claim_id;
            let current = fold.claims.get(&claim_id).ok_or(WorkbenchError::NotFound)?;
            if fold.versions.get(&objection_id).copied() != Some(version)
                || current.version != claim_version
            {
                return Err(WorkbenchError::Conflict);
            }
            let status = match status.as_str() {
                "Accepted" => claim::ObjectionStatus::Accepted,
                "Unresolved" => claim::ObjectionStatus::Unresolved,
                "Rejected" => claim::ObjectionStatus::Rejected,
                _ => {
                    return Err(WorkbenchError::Invalid(
                        "Choose an objection resolution".into(),
                    ))
                }
            };
            expected.insert(objection_id, version);
            expected.insert(claim_id, fold.versions[&claim_id]);
            if let Some(citation) = &raised.cited_evidence {
                expected.insert(citation.material_id, fold.versions[&citation.material_id]);
            }
            let resolution = claim::decide_resolve_objection(
                &objection,
                claim::ObjectionResolved {
                    schema_version: 1,
                    objection_id,
                    topic_id: request.topic_id,
                    claim_id,
                    status,
                    resolved_by: principal_id,
                    known_reason: optional_content(&mut writes, ids, known_reason),
                    review_event_id: (status == claim::ObjectionStatus::Accepted)
                        .then_some(source_event_id),
                },
            )
            .map_err(domain_error)?;
            if status == claim::ObjectionStatus::Accepted {
                required(&result, "A review result is required")?;
                let mut evidence = citations(evidence, &allowed, &fold, &mut expected)?;
                if evidence.is_empty() {
                    return Err(WorkbenchError::Invalid(
                        "Accepting an objection requires readable evidence".into(),
                    ));
                }
                if evidence.iter().any(|citation| {
                    fold.materials[&citation.material_id].registration.audience
                        != MaterialAudience::TopicMembers
                }) {
                    return Err(WorkbenchError::Invalid(
                        "Use evidence that every topic member can see to accept an objection"
                            .into(),
                    ));
                }
                // Match ordinary ReviewClaim: do not silently drop citations the
                // reviewer cannot inspect. They are not new confirming evidence.
                for citation in &current.current.evidence {
                    if !allowed.contains(&citation.material_id) {
                        expected.insert(citation.material_id, fold.versions[&citation.material_id]);
                        evidence.push(citation.clone());
                    }
                }
                let review = claim::decide_review(
                    &claim_state(&snapshot, claim_id),
                    claim::ReviewClaim {
                        claim_id,
                        topic_id: request.topic_id,
                        state: parse_state(&state)?,
                        evidence,
                        interprets: None,
                        condition: optional_content(&mut writes, ids, condition),
                        result: content(&mut writes, ids, result),
                        reviewer: principal_id,
                    },
                )
                .map_err(domain_error)?;
                corrected_claim = Some(claim_id);
                premise_source = Some(super::premise::PremiseSource::Correction { claim_id });
                additional_events.push((objection_id, DomainEvent::ObjectionResolved(resolution)));
                (claim_id, DomainEvent::ClaimReviewed(review))
            } else {
                (objection_id, DomainEvent::ObjectionResolved(resolution))
            }
        }
        // Normalized to `RecordClaim` above; an adoption never reaches here
        // unverified, and never becomes any other command.
        WorkbenchActionWire::AdoptClaimDraft { .. } => return Err(WorkbenchError::Unavailable),
        // Handled by `material_deletion` before this function is reached.
        WorkbenchActionWire::RequestMaterialDeletion { .. } => {
            return Err(WorkbenchError::Unavailable)
        }
    };
    let receipt = Box::pin(commit_workbench_batch(WorkbenchBatch {
        commit,
        ids,
        clock,
        principal,
        principal_id,
        snapshot: &snapshot,
        fold: &fold,
        key,
        digest,
        expected,
        writes,
        attachment_writes,
        additional_events,
        topic_state,
        source_event_id,
        corrected_claim,
        objection_command,
        premise_graph,
        premise_claims,
        premise_source,
        target_id,
        event,
        result_bytes: None,
    }))
    .await?;
    let mut result: WorkbenchResultWire =
        serde_json::from_slice(&receipt.result_bytes).map_err(|_| WorkbenchError::Unavailable)?;
    result.cursor = receipt
        .cursor_tokens
        .into_iter()
        .last()
        .ok_or(WorkbenchError::Unavailable)?;
    Ok((result, false))
}

/// What the shared tail of a material-changing or workbench command needs:
/// the judged event with its stream, everything read from the one snapshot
/// and the idempotency record. [`commit_workbench_batch`] derives the change
/// cause reaction (topic advance, alignment invalidation, reconsideration,
/// premise advance) and commits it all atomically.
pub(crate) struct WorkbenchBatch<'a> {
    pub(crate) commit: &'a dyn CommitPort,
    pub(crate) ids: &'a dyn IdPort,
    pub(crate) clock: &'a dyn ClockPort,
    pub(crate) principal: &'a Principal,
    pub(crate) principal_id: Uuid,
    pub(crate) snapshot: &'a WorkbenchSnapshot,
    pub(crate) fold: &'a Fold,
    pub(crate) key: IdempotencyKey,
    pub(crate) digest: [u8; 32],
    /// The streams the command declares, at their s1 versions.
    pub(crate) expected: BTreeMap<Uuid, u64>,
    pub(crate) writes: Vec<ContentWrite>,
    pub(crate) attachment_writes: Vec<AttachmentWrite>,
    pub(crate) additional_events: Vec<(Uuid, DomainEvent)>,
    pub(crate) topic_state: ideapot_domain::topic::TopicWorkbenchState,
    pub(crate) source_event_id: Uuid,
    pub(crate) corrected_claim: Option<Uuid>,
    pub(crate) objection_command: bool,
    pub(crate) premise_graph: Option<crate::PremiseGraph>,
    pub(crate) premise_claims: BTreeSet<Uuid>,
    pub(crate) premise_source: Option<super::premise::PremiseSource>,
    pub(crate) target_id: Uuid,
    pub(crate) event: DomainEvent,
    /// The idempotency result stored with the batch; the workbench result
    /// (target id) when absent.
    pub(crate) result_bytes: Option<Vec<u8>>,
}

/// Commits one judged workbench event with every reaction it causes.
pub(crate) async fn commit_workbench_batch(
    batch: WorkbenchBatch<'_>,
) -> Result<crate::CommitReceipt, WorkbenchError> {
    let WorkbenchBatch {
        commit,
        ids,
        clock,
        principal,
        principal_id,
        snapshot,
        fold,
        key,
        digest,
        mut expected,
        writes,
        attachment_writes,
        mut additional_events,
        topic_state,
        source_event_id,
        corrected_claim,
        objection_command,
        premise_graph,
        premise_claims,
        premise_source,
        target_id,
        event,
        result_bytes,
    } = batch;
    use ideapot_domain::topic;
    let topic_id = snapshot.access.facts.topic_id;
    if premise_graph.is_some() {
        expected.extend(super::premise::premise_declarations(
            topic_id,
            &premise_claims,
            &fold.versions,
        ));
    }
    let changed_material = match &event {
        DomainEvent::MaterialRevised(e) => Some((
            e.material_id,
            e.version,
            ideapot_domain::cause::ChangeCauseKind::MaterialRevised,
        )),
        DomainEvent::MaterialWithdrawn(e) => Some((
            e.material_id,
            fold.materials[&e.material_id].version,
            ideapot_domain::cause::ChangeCauseKind::MaterialWithdrawn,
        )),
        DomainEvent::MaterialAccessLost(e) => Some((
            e.material_id,
            fold.materials[&e.material_id].version,
            ideapot_domain::cause::ChangeCauseKind::MaterialAccessLost,
        )),
        _ => None,
    };
    let revised_invariant = match &event {
        DomainEvent::TopicInvariantRevised(event) => Some(event.invariant_id),
        _ => None,
    };
    let reaction = if let Some(invariant_id) = revised_invariant {
        Some((
            None,
            None,
            ideapot_domain::cause::ChangeCause {
                kind: ideapot_domain::cause::ChangeCauseKind::InvariantRevised,
                target: ideapot_domain::cause::ChangeTarget::Invariant { id: invariant_id },
                event_id: source_event_id,
            },
        ))
    } else if let Some(claim_id) = corrected_claim {
        Some((
            None,
            None,
            ideapot_domain::cause::ChangeCause {
                kind: ideapot_domain::cause::ChangeCauseKind::ClaimCorrected,
                target: ideapot_domain::cause::ChangeTarget::Claim { id: claim_id },
                event_id: source_event_id,
            },
        ))
    } else {
        changed_material
            .filter(|(id, _, _)| {
                fold.materials[id].registration.audience == MaterialAudience::TopicMembers
            })
            .map(|(id, version, kind)| {
                (
                    Some(id),
                    Some(version),
                    ideapot_domain::cause::ChangeCause {
                        kind,
                        target: ideapot_domain::cause::ChangeTarget::Material { id },
                        event_id: source_event_id,
                    },
                )
            })
    };
    let premise = premise_graph
        .as_ref()
        .zip(premise_source)
        .and_then(|(graph, source)| {
            super::premise::premise_reaction(&super::premise::PremiseReactionRequest {
                topic_id,
                graph,
                source,
                source_event_id,
            })
        });
    // Without a direct cause the premise cause takes the existing reaction
    // path; with one, the direct reaction stays as is and one premise advance
    // follows it.
    let (reaction, premise_advance) = match (reaction, &premise) {
        (None, Some(premise)) => (Some((None, None, premise.cause.clone())), None),
        (reaction, premise) => (
            reaction,
            premise.as_ref().map(|premise| premise.cause.clone()),
        ),
    };
    if let Some((material_id, material_version, cause)) = reaction {
        // The invariant revision itself advances the topic stream exactly once.
        if revised_invariant.is_none() {
            let advanced = topic::decide_advance_context(
                &topic_state,
                topic::AdvanceTopicContext {
                    topic_id,
                    material_id,
                    material_version,
                    cause: Some(cause.clone()),
                    advanced_by: principal_id,
                },
            )
            .map_err(domain_error)?;
            additional_events.push((topic_id, DomainEvent::TopicContextAdvanced(advanced)));
        }
        let mut alignments = BTreeMap::new();
        for recorded in &snapshot.events {
            let alignment_id = match &recorded.event {
                DomainEvent::AlignmentRecorded(e) => Some(e.alignment_id),
                DomainEvent::AlignmentInvalidated(e) => Some(e.alignment_id),
                _ => None,
            };
            if let Some(id) = alignment_id {
                ideapot_domain::alignment::evolve(
                    alignments
                        .entry(id)
                        .or_insert_with(ideapot_domain::alignment::AlignmentState::default),
                    &recorded.event,
                );
            }
        }
        for (alignment_id, state) in alignments {
            let Some(recorded) = &state.alignment else {
                continue;
            };
            if recorded.topic_version != snapshot.access.facts.version
                || state.invalidated.is_some()
            {
                continue;
            }
            let invalidated = ideapot_domain::alignment::decide_invalidate_alignment(
                &state,
                ideapot_domain::alignment::InvalidateAlignment {
                    alignment_id,
                    topic_id,
                    member: recorded.member,
                    topic_version: snapshot
                        .access
                        .facts
                        .version
                        .checked_add(1)
                        .ok_or(WorkbenchError::Conflict)?,
                    material_id,
                    material_version,
                    cause: Some(cause.clone()),
                },
            )
            .map_err(domain_error)?;
            expected.insert(
                alignment_id,
                fold.versions
                    .get(&alignment_id)
                    .copied()
                    .unwrap_or_default(),
            );
            additional_events.push((alignment_id, DomainEvent::AlignmentInvalidated(invalidated)));
        }
        if let Some(invariant_id) = revised_invariant {
            // Guard complete heads, not the privacy-filtered count of topic facts.
            // A newer import or link must never be omitted from this revision's impact decision.
            expected.extend(
                snapshot
                    .artifact_streams
                    .iter()
                    .map(|(stream_id, head)| (*stream_id, head.stream_version)),
            );
            additional_events.extend(super::artifact_handler::artifact_invariant_impacts(
                snapshot,
                invariant_id,
                &cause,
            )?);
        }
    }
    if let Some(cause) = premise_advance {
        let advanced = topic::decide_advance_context(
            &topic_state,
            topic::AdvanceTopicContext {
                topic_id,
                material_id: None,
                material_version: None,
                cause: Some(cause),
                advanced_by: principal_id,
            },
        )
        .map_err(domain_error)?;
        additional_events.push((topic_id, DomainEvent::TopicContextAdvanced(advanced)));
    }
    // Derive causes from the exact batch carriers, preserving their order.
    // An invariant revision is itself the topic advance; premise overlap can
    // add a second topic event after the direct reaction.
    let mut reconsideration_causes = Vec::new();
    if let DomainEvent::TopicInvariantRevised(revised) = &event {
        reconsideration_causes.push(ideapot_domain::cause::ChangeCause {
            kind: ideapot_domain::cause::ChangeCauseKind::InvariantRevised,
            target: ideapot_domain::cause::ChangeTarget::Invariant {
                id: revised.invariant_id,
            },
            event_id: source_event_id,
        });
    }
    reconsideration_causes.extend(
        additional_events
            .iter()
            .filter_map(|(_, event)| match event {
                DomainEvent::TopicContextAdvanced(advanced) => advanced.cause.clone(),
                _ => None,
            }),
    );
    if !reconsideration_causes.is_empty() {
        let topic_events = additional_events
            .iter()
            .filter(|(stream, _)| *stream == topic_id)
            .count() as u64
            + u64::from(target_id == topic_id);
        let reaction =
            super::reconsideration::react(super::reconsideration::ReconsiderationReactionInput {
                snapshot,
                topic_id,
                topic_version: snapshot
                    .access
                    .facts
                    .version
                    .checked_add(topic_events)
                    .ok_or(WorkbenchError::Conflict)?,
                causes: reconsideration_causes,
            })?;
        expected.extend(
            reaction
                .expected
                .into_iter()
                .map(|item| (item.stream_id, item.version)),
        );
        // Keep the opening fact available here for subsequent atomic reactions.
        let _opened = reaction.opened;
        additional_events.extend(reaction.events);
    }
    let result = WorkbenchResultWire {
        target_id: match &event {
            DomainEvent::TopicInvariantProposed(event) => event.invariant_id,
            DomainEvent::TopicInvariantRevised(event) => event.invariant_id,
            DomainEvent::ClaimReviewed(_) if corrected_claim.is_some() => additional_events
                .iter()
                .find_map(|(_, event)| match event {
                    DomainEvent::ObjectionResolved(event) => Some(event.objection_id),
                    _ => None,
                })
                .ok_or(WorkbenchError::Unavailable)?,
            _ => target_id,
        },
        cursor: String::new(),
    };
    let deletion_request = matches!(&event, DomainEvent::MaterialDeletionRequested(_));
    let adopted_claim =
        matches!(&event, DomainEvent::ClaimRecorded(claim) if claim.proposal_origin.is_some());
    additional_events.insert(0, (target_id, event));
    let recorded_at = clock.now_micros();
    let events = additional_events
        .into_iter()
        .enumerate()
        .map(|(index, (stream_id, event))| RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: if index == 0 {
                    source_event_id
                } else {
                    ids.next_event_id()
                },
                causation_id: if index == 0
                    || (changed_material.is_none()
                        && corrected_claim.is_none()
                        && revised_invariant.is_none()
                        && premise.is_none())
                {
                    key.key
                } else {
                    source_event_id
                },
                correlation_id: key.key,
                actor: principal.actor.clone(),
                recorded_at,
                stream_id,
                payload: crate::canonicalize(&event),
            },
            event,
        })
        .collect();
    let reservation_judged_at_micros = (!attachment_writes.is_empty()).then_some(recorded_at);
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: if objection_command
                || deletion_request
                || revised_invariant.is_some()
                || adopted_claim
                || changed_material.is_some_and(|(_, _, kind)| {
                    kind != ideapot_domain::cause::ChangeCauseKind::MaterialRevised
                        || fold.materials[&target_id].registration.audience
                            == MaterialAudience::Registrant
                }) {
                Some(crate::TopicSnapshotGuard::for_topic(
                    topic_id,
                    snapshot.access.authorization_position,
                ))
            } else {
                None
            },
            expected_versions: expected
                .into_iter()
                .map(|(stream_id, version)| ExpectedStreamVersion { stream_id, version })
                .collect(),
            events,
            content_writes: writes,
            attachment_writes,
            reservation_judged_at_micros,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: match result_bytes {
                    Some(bytes) => bytes,
                    None => serde_json::to_vec(&result).map_err(|_| WorkbenchError::Unavailable)?,
                },
            },
        })
        .await?;
    Ok(receipt)
}

fn private_material_revision(
    principal: Uuid,
    snapshot: &WorkbenchSnapshot,
    fold: &Fold,
    citation: &MaterialCitationWire,
) -> Option<PrivateMaterialRevisionWire> {
    let material = fold.materials.get(&citation.material_id)?;
    if material.registration.audience != MaterialAudience::Registrant
        || material.registration.registered_by != principal
        || citation.version >= material.version
    {
        return None;
    }
    let source = snapshot.events.iter().rev().find(|record| {
        matches!(&record.event, DomainEvent::MaterialRevised(event)
            if event.material_id == citation.material_id && event.version == material.version)
    })?;
    let cause = ideapot_domain::cause::ChangeCause {
        kind: ideapot_domain::cause::ChangeCauseKind::MaterialRevised,
        target: ideapot_domain::cause::ChangeTarget::Material {
            id: citation.material_id,
        },
        event_id: source.header.event_id,
    };
    Some(PrivateMaterialRevisionWire {
        previous_version: citation.version,
        current_version: material.version,
        cause: cause_wire(&cause),
    })
}

pub(crate) fn cause_wire(cause: &ideapot_domain::cause::ChangeCause) -> ChangeCauseWire {
    use ideapot_domain::cause::{ChangeCauseKind as K, ChangeTarget as T};
    ChangeCauseWire {
        kind: match cause.kind {
            K::MaterialRevised => "MaterialRevised",
            K::MaterialWithdrawn => "MaterialWithdrawn",
            K::MaterialAccessLost => "MaterialAccessLost",
            K::ClaimCorrected => "ClaimCorrected",
            K::InvariantRevised => "InvariantRevised",
            K::PremiseChanged => "PremiseChanged",
            K::ParticipationScopeAccepted => "ParticipationScopeAccepted",
            K::ClientStatementRecorded => "ClientStatementRecorded",
            K::ClientReviewRecorded => "ClientReviewRecorded",
            K::ConceptCorrected => "ConceptCorrected",
        }
        .into(),
        target: match cause.target {
            T::Material { id } => ChangeTargetWire::Material { id },
            T::Claim { id } => ChangeTargetWire::Claim { id },
            T::Invariant { id } => ChangeTargetWire::Invariant { id },
            // A premise carrier has no material, so it never reaches a material DTO.
            T::Decision { id } => ChangeTargetWire::Decision { id },
            T::ScopeObjection { id } => ChangeTargetWire::ScopeObjection { id },
            // A client-statement carrier has no material either: it never
            // reaches a context-change, invalidation or private-revision DTO.
            T::ClientStatement { id } => ChangeTargetWire::ClientStatement { id },
            // So does a client-review carrier.
            T::ClientReview { id } => ChangeTargetWire::ClientReview { id },
            T::ConceptMeaning { concept, meaning } => {
                ChangeTargetWire::ConceptMeaning { concept, meaning }
            }
        },
        event_id: cause.event_id,
    }
}
pub(crate) fn source_change_reason<'a>(
    snapshot: &'a WorkbenchSnapshot,
    cause: Option<&ideapot_domain::cause::ChangeCause>,
    material_id: Uuid,
    version: u64,
) -> Option<&'a ContentRef> {
    snapshot.events.iter().find_map(|record| {
        if cause.is_some_and(|cause| cause.event_id != record.header.event_id) {
            return None;
        }
        match &record.event {
            DomainEvent::MaterialRevised(e)
                if e.material_id == material_id && e.version == version =>
            {
                Some(&e.reason)
            }
            DomainEvent::MaterialWithdrawn(e)
                if cause.is_some() && e.material_id == material_id =>
            {
                Some(&e.reason)
            }
            DomainEvent::MaterialAccessLost(e)
                if cause.is_some() && e.material_id == material_id =>
            {
                Some(&e.reason)
            }
            _ => None,
        }
    })
}

#[cfg(test)]
mod cause_wire_tests {
    use super::*;

    #[test]
    fn client_statement_cause_keeps_its_tag_and_statement_target() {
        let cause = ideapot_domain::cause::ChangeCause {
            kind: ideapot_domain::cause::ChangeCauseKind::ClientStatementRecorded,
            target: ideapot_domain::cause::ChangeTarget::ClientStatement {
                id: Uuid::from_u128(3),
            },
            event_id: Uuid::from_u128(7),
        };
        assert_eq!(
            cause_wire(&cause),
            ChangeCauseWire {
                kind: "ClientStatementRecorded".into(),
                target: ChangeTargetWire::ClientStatement {
                    id: Uuid::from_u128(3)
                },
                event_id: Uuid::from_u128(7),
            }
        );
    }
}

#[cfg(test)]
mod refresh_fact_tests {
    use super::*;
    use crate::testkit::{
        blob_memory::MemoryBlobStore,
        commit_memory::MemoryCommitPort,
        connector_stub::seed_connector_scope,
        determinism_fakes::{FakeClock, FakeId},
        extraction_stub::StubExtractionPort,
    };
    use crate::{
        canonicalize, connector_scope_stream_id, handle_membership, handle_open_topic,
        handle_workbench, Actor, ActorKind, ConnectorKind, ConnectorScopeEvent,
        ConnectorScopeRevoked, ConnectorVersion, ContentDigest, LedgerReaderPort,
        MaterialAccessLost, MaterialAccessRestored, MaterialRevised, MaterialUpstreamChanged,
        MaterialWithdrawn, MembershipAction, MembershipRequest, OnlineFormat, OpenTopicRequest,
        SourceBoundary, TopicWorkbenchService, WorkbenchCommandPorts,
    };
    use std::cell::Cell;

    const OWNER: u128 = 1;
    const MEMBER: u128 = 2;
    const MATERIAL: u128 = 0x700;
    const OLD: &[u8] = b"# Old\n";
    const NEWER: &[u8] = b"# Newer\n";

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn reference(n: u128) -> ContentRef {
        ContentRef {
            content_id: id(n),
            version: 1,
        }
    }

    fn human(n: u128) -> Principal {
        Principal {
            actor: Actor {
                kind: ActorKind::Human,
                id: id(n).to_string(),
            },
        }
    }

    struct World {
        store: Arc<MemoryCommitPort>,
        ids: FakeId,
        clock: Arc<FakeClock>,
        topic: Uuid,
        grant: Uuid,
        command: Cell<u128>,
    }

    impl World {
        async fn new() -> Self {
            let store = Arc::new(MemoryCommitPort::default());
            store.set_handle(id(OWNER), "owner");
            store.set_handle(id(MEMBER), "mina");
            let ids = FakeId::new(1_000_000, 1_000);
            let clock = Arc::new(FakeClock::new(1_700_000_000_000));
            let opened = handle_open_topic(
                store.as_ref(),
                &ids,
                clock.as_ref(),
                &human(OWNER),
                OpenTopicRequest {
                    command_id: id(0xC0DE_0000),
                    title: "Refresh".into(),
                    purpose: "Observe the source".into(),
                },
            )
            .await
            .expect("open topic");
            let grant = seed_connector_scope(
                store.as_ref(),
                store.as_ref(),
                opened.topic_id,
                "fake-docs",
                "http://connector-fake:8090",
                "/",
            )
            .await;
            let world = Self {
                store,
                ids,
                clock,
                topic: opened.topic_id,
                grant,
                command: Cell::new(0xC0DE_0001),
            };
            handle_membership(
                world.store.as_ref(),
                world.store.clone(),
                &world.ids,
                world.clock.as_ref(),
                &human(OWNER),
                MembershipRequest {
                    command_id: world.next_command(),
                    topic_id: world.topic,
                    member_id: id(MEMBER),
                    action: MembershipAction::Admit,
                },
            )
            .await
            .expect("admit");
            world
        }

        fn next_command(&self) -> Uuid {
            let next = self.command.get();
            self.command.set(next + 1);
            id(next)
        }

        fn source(&self, body: &[u8], marker: Option<u128>) -> ConnectorSource {
            ConnectorSource {
                kind: ConnectorKind::Web,
                connection: "fake-docs".into(),
                provider: reference(14),
                boundary: SourceBoundary::ConnectionInternal,
                collected_at_micros: 1_700_000_000_000_000,
                version: Some(ConnectorVersion::ETag),
                format: Some(OnlineFormat::Markdown),
                body_sha256: Some(ContentDigest::of(body)),
                issue: None,
                revision: marker.map(reference),
                git: None,
                grant: Some(self.grant),
                conversation: None,
            }
        }

        async fn append(
            &self,
            stream: Uuid,
            event: DomainEvent,
            actor: u128,
            writes: &[(u128, &str)],
        ) {
            let expected = self.store.load_events(stream).await.expect("stream").len() as u64;
            self.store
                .commit(CommitBatch {
                    topic_guard: None,
                    expected_versions: vec![ExpectedStreamVersion {
                        stream_id: stream,
                        version: expected,
                    }],
                    events: vec![RecordedDomainEvent {
                        header: EventHeader {
                            schema_version: 1,
                            event_id: self.ids.next_event_id(),
                            causation_id: id(0xdead),
                            correlation_id: id(0xdead),
                            actor: human(actor).actor,
                            recorded_at: 1,
                            stream_id: stream,
                            payload: canonicalize(&event),
                        },
                        event,
                    }],
                    content_writes: writes
                        .iter()
                        .map(|(content, body)| ContentWrite {
                            reference: reference(*content),
                            body: (*body).into(),
                        })
                        .collect(),
                    attachment_writes: Vec::new(),
                    reservation_judged_at_micros: None,
                    idempotency: IdempotencyRecord {
                        key: IdempotencyKey {
                            principal_id: id(actor),
                            command_type: "Fixture".into(),
                            scope_marker: stream.to_string(),
                            key: self.ids.next_uuid(),
                        },
                        request_digest: [0; 32],
                        result_bytes: vec![],
                    },
                })
                .await
                .expect("fixture event");
        }

        async fn append_material(&self, event: DomainEvent, actor: u128, writes: &[(u128, &str)]) {
            self.append(id(MATERIAL), event, actor, writes).await;
        }

        fn registration(&self, connector: Option<ConnectorSource>) -> MaterialRegistered {
            MaterialRegistered {
                schema_version: 1,
                material_id: id(MATERIAL),
                topic_id: self.topic,
                title: reference(10),
                body: reference(11),
                original_location: Some(reference(12)),
                source_revision: Some(reference(13)),
                authored_at_micros: None,
                audience: MaterialAudience::Registrant,
                registered_by: id(OWNER),
                attachment: None,
                offline: None,
                connector,
            }
        }

        async fn register(&self) {
            let event = self.registration(Some(self.source(OLD, None)));
            self.append_material(
                DomainEvent::MaterialRegistered(event),
                OWNER,
                &[
                    (10, "Doc"),
                    (11, "# Old\n"),
                    (12, "http://connector-fake:8090/doc.md"),
                    (13, "\"v1\""),
                    (14, "Fake team docs"),
                ],
            )
            .await;
        }

        fn observation(&self, source: ConnectorSource) -> MaterialUpstreamChanged {
            MaterialUpstreamChanged {
                schema_version: 1,
                material_id: id(MATERIAL),
                topic_id: self.topic,
                observed_by: id(OWNER),
                compared_version: 1,
                body: reference(20),
                connector: source,
                reviewed_at_source: None,
            }
        }

        async fn observe(&self, event: MaterialUpstreamChanged) {
            // Content is write-once, so each observation brings its own refs.
            let mut writes = vec![(event.body.content_id.as_u128(), "observed body")];
            if let Some(marker) = &event.connector.revision {
                writes.push((marker.content_id.as_u128(), "observed marker"));
            }
            self.append_material(DomainEvent::MaterialUpstreamChanged(event), OWNER, &writes)
                .await;
        }

        async fn lose(&self, by: u128) {
            // Every report writes its own reason content.
            let reason = 0x900 + (self.next_command().as_u128() - 0xC0DE_0000);
            self.append_material(
                DomainEvent::MaterialAccessLost(MaterialAccessLost {
                    schema_version: 1,
                    material_id: id(MATERIAL),
                    topic_id: self.topic,
                    reported_by: id(by),
                    reason: reference(reason),
                }),
                by,
                &[(reason, "The source denied access")],
            )
            .await;
        }

        async fn restore(&self, by: u128) {
            self.append_material(
                DomainEvent::MaterialAccessRestored(MaterialAccessRestored {
                    schema_version: 1,
                    material_id: id(MATERIAL),
                    topic_id: self.topic,
                    restored_by: id(by),
                }),
                by,
                &[],
            )
            .await;
        }

        async fn fold(&self) -> Fold {
            let snapshot = self
                .store
                .workbench_snapshot(self.topic)
                .await
                .expect("snapshot")
                .expect("topic");
            Fold::from_snapshot(&snapshot)
        }

        fn service(&self) -> TopicWorkbenchService {
            TopicWorkbenchService::new(
                self.store.clone(),
                self.store.clone(),
                self.store.clone(),
                self.clock.clone(),
            )
        }

        async fn cite(&self) {
            handle_workbench(
                WorkbenchCommandPorts {
                    commit: self.store.as_ref(),
                    reads: self.store.clone(),
                    access: self.store.clone(),
                    blobs: &MemoryBlobStore::new(),
                    content_store: self.store.as_ref(),
                    extraction: &StubExtractionPort::new(),
                    ids: &self.ids,
                    clock: self.clock.as_ref(),
                },
                &human(OWNER),
                WorkbenchCommandWire {
                    command_id: self.next_command(),
                    topic_id: self.topic,
                    action: WorkbenchActionWire::RecordClaim {
                        body: "Claim".into(),
                        form: "Claim".into(),
                        state: "Verified fact".into(),
                        evidence: vec![MaterialCitationWire {
                            material_id: id(MATERIAL),
                            version: 1,
                        }],
                        condition: None,
                        scope: None,
                        review_result: Some("Checked".into()),
                        interprets: Vec::new(),
                    },
                },
            )
            .await
            .expect("claim citing the online material");
        }
    }

    #[tokio::test]
    async fn an_observation_leaves_everything_the_topic_decides_on_unchanged() {
        let w = World::new().await;
        w.register().await;
        w.cite().await;
        let before_fold = w.fold().await;
        let before = w.service().read(id(OWNER), w.topic).await.expect("read");
        assert_eq!(before.claims.len(), 1);

        w.observe(w.observation(w.source(NEWER, Some(21)))).await;
        let after_fold = w.fold().await;
        let after = w.service().read(id(OWNER), w.topic).await.expect("read");

        let (b, a) = (
            &before_fold.materials[&id(MATERIAL)],
            &after_fold.materials[&id(MATERIAL)],
        );
        let pending = a.pending_upstream.as_ref().expect("a pending observation");
        assert_eq!(pending.compared_version, 1);
        assert_eq!(pending.body, reference(20));
        assert_eq!(pending.connector.revision, Some(reference(21)));
        assert!(b.pending_upstream.is_none());
        assert_eq!((b.version, &b.body), (a.version, &a.body));
        assert_eq!(b.excluded(), a.excluded());
        assert!(!a.excluded());
        assert_eq!(b.ai_excluded(), a.ai_excluded());
        assert!(a.ai_excluded(), "an online material never reaches the AI");
        assert_eq!(b.unavailable(), a.unavailable());
        assert!(a.history.len() == 1 && a.access_losses.is_empty());
        assert_eq!(before.topic_version, after.topic_version);
        let bare = |mut materials: Vec<MaterialWire>| {
            for material in &mut materials {
                material.online = None;
            }
            materials
        };
        assert_eq!(
            bare(before.materials.clone()),
            bare(after.materials.clone())
        );
        assert_eq!(before.claims, after.claims);
        assert_eq!(before.summary, after.summary);
        assert_eq!(before.invariants, after.invariants);
        for claim in &after.claims {
            assert_eq!(after.claim_review_need(claim), None);
        }
    }

    #[tokio::test]
    async fn an_observation_of_the_current_content_clears_the_pending_one() {
        let w = World::new().await;
        w.register().await;
        w.observe(w.observation(w.source(NEWER, Some(21)))).await;
        assert!(w.fold().await.materials[&id(MATERIAL)]
            .pending_upstream
            .is_some());
        let mut back = w.observation(w.source(OLD, Some(22)));
        back.body = reference(23);
        w.observe(back).await;
        let fold = w.fold().await;
        let material = &fold.materials[&id(MATERIAL)];
        assert!(material.pending_upstream.is_none());
        assert!(!material.malformed() && !material.excluded());
    }

    #[tokio::test]
    async fn an_adopting_revision_ends_the_pending_observation() {
        let w = World::new().await;
        w.register().await;
        w.observe(w.observation(w.source(NEWER, Some(21)))).await;
        w.append_material(
            DomainEvent::MaterialRevised(MaterialRevised {
                schema_version: 1,
                material_id: id(MATERIAL),
                topic_id: w.topic,
                version: 2,
                body: reference(30),
                reason: reference(31),
                revised_by: id(OWNER),
                attachment: None,
                connector: Some(w.source(NEWER, Some(32))),
            }),
            OWNER,
            &[(30, "# Newer\n"), (31, "Adopted"), (32, "\"v2\"")],
        )
        .await;
        let fold = w.fold().await;
        let material = &fold.materials[&id(MATERIAL)];
        assert_eq!(material.version, 2);
        assert_eq!(material.body, reference(30));
        assert!(material.pending_upstream.is_none());
        assert!(!material.malformed() && !material.excluded());
        assert_eq!(
            material.source_revision_ref(true),
            Some(&reference(32)),
            "the adopted version shows its own marker"
        );
    }

    #[tokio::test]
    async fn a_restoration_closes_only_the_restoring_reporters_own_loss() {
        let w = World::new().await;
        w.register().await;
        w.lose(MEMBER).await;
        w.lose(OWNER).await;
        assert_eq!(
            w.fold().await.materials[&id(MATERIAL)].access_losses.len(),
            2
        );
        w.restore(OWNER).await;
        let fold = w.fold().await;
        let material = &fold.materials[&id(MATERIAL)];
        assert_eq!(material.access_losses.len(), 1);
        assert_eq!(material.access_losses[0].by, id(MEMBER));
        assert_eq!(material.access_restorations.len(), 1);
        assert_eq!(material.access_restorations[0].by, id(OWNER));
        assert!(material.unavailable() && material.excluded());
        assert!(!material.malformed());
    }

    #[tokio::test]
    async fn a_restoration_makes_a_material_with_no_other_loss_available_again() {
        let w = World::new().await;
        w.register().await;
        w.lose(OWNER).await;
        assert!(w.fold().await.materials[&id(MATERIAL)].excluded());
        w.restore(OWNER).await;
        let fold = w.fold().await;
        let material = &fold.materials[&id(MATERIAL)];
        assert!(!material.unavailable() && !material.excluded());
        // A later loss by the same reporter is a new open entry.
        w.lose(OWNER).await;
        assert!(w.fold().await.materials[&id(MATERIAL)].unavailable());
    }

    #[tokio::test]
    async fn a_restoration_neither_undoes_a_withdrawal_nor_lifts_a_scope_revoke() {
        let w = World::new().await;
        w.register().await;
        w.lose(OWNER).await;
        w.append_material(
            DomainEvent::MaterialWithdrawn(MaterialWithdrawn {
                schema_version: 1,
                material_id: id(MATERIAL),
                topic_id: w.topic,
                withdrawn_by: id(OWNER),
                reason: reference(50),
            }),
            OWNER,
            &[(50, "Removed at the source")],
        )
        .await;
        w.restore(OWNER).await;
        let fold = w.fold().await;
        let material = &fold.materials[&id(MATERIAL)];
        assert!(material.withdrawal.is_some());
        assert!(material.access_losses.is_empty());
        assert!(material.unavailable() && material.excluded());

        let revoked = World::new().await;
        revoked.register().await;
        revoked.lose(OWNER).await;
        let scope_stream = connector_scope_stream_id(revoked.topic);
        revoked
            .append(
                scope_stream,
                DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
                    ConnectorScopeRevoked {
                        topic_id: revoked.topic,
                        grant_id: revoked.grant,
                        revoked_by: id(OWNER),
                    },
                )),
                OWNER,
                &[],
            )
            .await;
        revoked.restore(OWNER).await;
        let fold = revoked.fold().await;
        let material = &fold.materials[&id(MATERIAL)];
        assert!(material.access_losses.is_empty());
        assert!(material.scope_revoked() && material.excluded());
    }

    #[tokio::test]
    async fn facts_that_contradict_the_material_make_it_malformed_and_its_read_unavailable() {
        enum Case {
            ObservationOnPlainMaterial,
            RestorationOnPlainMaterial,
            RestorerIsNotTheRegistrant,
            ObserverIsNotTheRegistrant,
            OtherConnection,
            ComparedVersionIsNotCurrent,
            DigestMissing,
            ObservationInOtherStream,
            RestorationInOtherStream,
            RestorationWithoutLoss,
            DuplicateRestoration,
            RestorationOfAnotherReportersLoss,
        }
        for (name, case) in [
            (
                "observation on a plain material",
                Case::ObservationOnPlainMaterial,
            ),
            (
                "restoration on a plain material",
                Case::RestorationOnPlainMaterial,
            ),
            (
                "restorer is not the registrant",
                Case::RestorerIsNotTheRegistrant,
            ),
            (
                "observer is not the registrant",
                Case::ObserverIsNotTheRegistrant,
            ),
            ("another connection", Case::OtherConnection),
            (
                "compared version is not current",
                Case::ComparedVersionIsNotCurrent,
            ),
            ("digest missing", Case::DigestMissing),
            (
                "observation in another stream",
                Case::ObservationInOtherStream,
            ),
            (
                "restoration in another stream",
                Case::RestorationInOtherStream,
            ),
            (
                "restoration right after registration",
                Case::RestorationWithoutLoss,
            ),
            ("duplicate restoration", Case::DuplicateRestoration),
            (
                "restoration with only another reporter's loss",
                Case::RestorationOfAnotherReportersLoss,
            ),
        ] {
            let w = World::new().await;
            let plain = matches!(
                case,
                Case::ObservationOnPlainMaterial | Case::RestorationOnPlainMaterial
            );
            if plain {
                w.append_material(
                    DomainEvent::MaterialRegistered(w.registration(None)),
                    OWNER,
                    &[(10, "Doc"), (11, "# Old\n"), (12, "Where"), (13, "Rev")],
                )
                .await;
            } else {
                w.register().await;
            }
            let observation = w.observation(w.source(NEWER, Some(21)));
            match case {
                Case::ObservationOnPlainMaterial => w.observe(observation).await,
                Case::RestorationOnPlainMaterial => w.restore(OWNER).await,
                Case::RestorerIsNotTheRegistrant => w.restore(MEMBER).await,
                Case::ObserverIsNotTheRegistrant => {
                    w.observe(MaterialUpstreamChanged {
                        observed_by: id(MEMBER),
                        ..observation
                    })
                    .await
                }
                Case::OtherConnection => {
                    let mut other = observation;
                    other.connector.connection = "fake-wiki".into();
                    w.observe(other).await
                }
                Case::ComparedVersionIsNotCurrent => {
                    w.observe(MaterialUpstreamChanged {
                        compared_version: 2,
                        ..observation
                    })
                    .await
                }
                Case::DigestMissing => {
                    let mut missing = observation;
                    missing.connector.body_sha256 = None;
                    w.observe(missing).await
                }
                Case::ObservationInOtherStream => {
                    w.append(
                        w.topic,
                        DomainEvent::MaterialUpstreamChanged(observation),
                        OWNER,
                        &[(20, "observed body"), (21, "observed marker")],
                    )
                    .await
                }
                Case::RestorationInOtherStream => {
                    w.lose(OWNER).await;
                    w.append(
                        w.topic,
                        DomainEvent::MaterialAccessRestored(MaterialAccessRestored {
                            schema_version: 1,
                            material_id: id(MATERIAL),
                            topic_id: w.topic,
                            restored_by: id(OWNER),
                        }),
                        OWNER,
                        &[],
                    )
                    .await
                }
                Case::RestorationWithoutLoss => w.restore(OWNER).await,
                Case::DuplicateRestoration => {
                    w.lose(OWNER).await;
                    w.restore(OWNER).await;
                    w.restore(OWNER).await
                }
                Case::RestorationOfAnotherReportersLoss => {
                    w.lose(MEMBER).await;
                    w.restore(OWNER).await
                }
            }
            let fold = w.fold().await;
            let material = &fold.materials[&id(MATERIAL)];
            assert!(material.malformed() && material.excluded(), "{name}");
            assert!(material.status().is_err(), "{name}");
            assert_eq!(
                w.service().read(id(OWNER), w.topic).await.map(|_| ()),
                Err(WorkbenchError::Unavailable),
                "{name}"
            );
        }
    }
}

#[cfg(test)]
mod git_fact_tests {
    use super::*;
    use crate::testkit::{
        commit_memory::MemoryCommitPort,
        connector_stub::seed_git_material,
        determinism_fakes::{FakeClock, FakeId},
    };
    use crate::{
        canonicalize, connector_scope_stream_id, handle_open_topic, Actor, ActorKind, CommitBatch,
        CommitPort, ConnectorScopeEvent, ConnectorScopeRevoked, DomainEvent, EventHeader,
        ExpectedStreamVersion, IdempotencyKey, IdempotencyRecord, LedgerReaderPort,
        OpenTopicRequest, RecordedDomainEvent,
    };

    const OWNER: u128 = 1;
    const MATERIAL: u128 = 0x700;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    async fn world() -> (Arc<MemoryCommitPort>, Uuid, Uuid) {
        let store = Arc::new(MemoryCommitPort::default());
        store.set_handle(id(OWNER), "owner");
        let ids = FakeId::new(1_000_000, 1_000);
        let clock = FakeClock::new(1_700_000_000_000);
        let topic = handle_open_topic(
            store.as_ref(),
            &ids,
            &clock,
            &Principal {
                actor: Actor {
                    kind: ActorKind::Human,
                    id: id(OWNER).to_string(),
                },
            },
            OpenTopicRequest {
                command_id: id(0xC0DE_0000),
                title: "Git".into(),
                purpose: "Read a repository".into(),
            },
        )
        .await
        .expect("open topic")
        .topic_id;
        let grant = seed_git_material(
            store.as_ref(),
            store.as_ref(),
            topic,
            id(MATERIAL),
            id(OWNER),
            "Guide",
            "# Guide\n",
        )
        .await;
        (store, topic, grant)
    }

    async fn folded(store: &MemoryCommitPort, topic: Uuid) -> Fold {
        let snapshot = store
            .workbench_snapshot(topic)
            .await
            .expect("snapshot")
            .expect("topic");
        Fold::from_snapshot(&snapshot)
    }

    #[tokio::test]
    async fn a_git_material_follows_the_connector_rules_without_a_kind_branch() {
        let (store, topic, grant) = world().await;
        let fold = folded(&store, topic).await;
        let material = &fold.materials[&id(MATERIAL)];
        assert_eq!(material.registration.audience, MaterialAudience::Registrant);
        assert!(!material.malformed() && !material.is_unconfirmed());
        assert!(!material.excluded() && !material.scope_revoked());
        // No AI input path takes it, as for every online material.
        assert!(material.ai_excluded());
        assert_eq!(material.status().expect("status").channel, "Git document");
        let source = material.current_connector().expect("a source");
        assert_eq!(source.grant, Some(grant));
        // The reviewed commit is not shown to anyone but the registrant.
        assert!(material.source_revision_ref(false).is_none());
        assert!(material.source_revision_ref(true).is_some());

        // Revoking its grant excludes it exactly like a web material.
        let stream = connector_scope_stream_id(topic);
        let version = store.load_events(stream).await.expect("events").len() as u64;
        let event = DomainEvent::ConnectorScope(ConnectorScopeEvent::ConnectorScopeRevoked(
            ConnectorScopeRevoked {
                topic_id: topic,
                grant_id: grant,
                revoked_by: id(OWNER),
            },
        ));
        store
            .commit(CommitBatch {
                expected_versions: vec![ExpectedStreamVersion {
                    stream_id: stream,
                    version,
                }],
                topic_guard: None,
                events: vec![RecordedDomainEvent {
                    header: EventHeader {
                        schema_version: 1,
                        event_id: id(0x5eed_9999),
                        causation_id: id(0xdead),
                        correlation_id: id(0xdead),
                        actor: Actor {
                            kind: ActorKind::Human,
                            id: id(OWNER).to_string(),
                        },
                        recorded_at: 2,
                        stream_id: stream,
                        payload: canonicalize(&event),
                    },
                    event,
                }],
                content_writes: Vec::new(),
                attachment_writes: Vec::new(),
                reservation_judged_at_micros: None,
                idempotency: IdempotencyRecord {
                    key: IdempotencyKey {
                        principal_id: id(OWNER),
                        command_type: "Fixture".into(),
                        scope_marker: stream.to_string(),
                        key: id(0x5eed_9998),
                    },
                    request_digest: [0; 32],
                    result_bytes: Vec::new(),
                },
            })
            .await
            .expect("revoke");
        let fold = folded(&store, topic).await;
        let material = &fold.materials[&id(MATERIAL)];
        assert!(material.scope_revoked() && material.excluded() && material.ai_excluded());
    }
}
