// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Ledger-backed selection, recipient preview, publication and revocation.
use super::workbench::handle;
use crate::{
    AccessReadPort, AccessService, AiSessionReadPort, ClockPort, CommitBatch, CommitPort,
    ContentRef, ContentStorePort, DomainEvent, ExpectedStreamVersion, IdPort, IdempotencyKey,
    IdempotencyRecord, MaterialAudience, MaterialRegistered, PortError, Principal,
    RecordedDomainEvent, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::sharing::{self, DerivativeInput, ShareState, SharedItem};
use ideapot_kernel::{
    hashchain::EventHeader,
    sha2::{Digest, Sha256},
};
use ideapot_wire::{sharing::*, workbench::OfflineMaterialWire};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SharingError {
    NotFound,
    Denied,
    Conflict,
    Unavailable,
    Invalid(String),
}
impl std::fmt::Display for SharingError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::NotFound => "not found",
            Self::Denied => {
                "Not shared: a recipient cannot access every input. Review the preview again."
            }
            Self::Conflict => "Sharing changed since the preview; review again.",
            Self::Unavailable => "Sharing unavailable",
            Self::Invalid(message) => message,
        })
    }
}
impl std::error::Error for SharingError {}
impl From<PortError> for SharingError {
    fn from(error: PortError) -> Self {
        match error {
            PortError::NotFound => Self::NotFound,
            PortError::Denied => Self::Denied,
            PortError::Conflict => Self::Conflict,
            PortError::Unavailable(_) => Self::Unavailable,
        }
    }
}
fn material(snapshot: &WorkbenchSnapshot, id: Uuid) -> Option<&MaterialRegistered> {
    snapshot
        .events
        .iter()
        .find_map(|recorded| match &recorded.event {
            DomainEvent::MaterialRegistered(item) if item.material_id == id => Some(item),
            _ => None,
        })
}
/// Whether the shared item is a material whose original text was asked to
/// be deleted: it is neither previewed, confirmed nor read from a share.
fn text_blocked(fold: &super::workbench::Fold, item: &SharedItem) -> bool {
    matches!(item, SharedItem::Material { material_id }
        if fold.materials.get(material_id).is_some_and(|refs| refs.text_blocked()))
}
/// Whether the material's original text was asked to be deleted: its title
/// is resolved for nobody.
pub(super) fn deletion_requested(snapshot: &WorkbenchSnapshot, id: Uuid) -> bool {
    snapshot.events.iter().any(|recorded| {
        matches!(&recorded.event, DomainEvent::MaterialDeletionRequested(asked)
            if asked.material_id == id)
    })
}
fn versions(snapshot: &WorkbenchSnapshot, viewer: Uuid) -> BTreeMap<Uuid, u64> {
    let hidden: BTreeSet<_> = snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::MaterialRegistered(item)
                if !AccessService::<dyn AccessReadPort>::material_visible(
                    viewer, snapshot, item,
                ) =>
            {
                Some(item.material_id)
            }
            _ => None,
        })
        .collect();
    let mut result = BTreeMap::new();
    for recorded in &snapshot.events {
        if hidden.contains(&recorded.header.stream_id) {
            continue;
        }
        *result.entry(recorded.header.stream_id).or_default() += 1;
    }
    result.insert(
        snapshot.access.facts.topic_id,
        snapshot.access.facts.version,
    );
    result
}
fn version_commitment(
    values: &BTreeMap<Uuid, u64>,
    topic_id: Uuid,
    selections: &[ShareSelectionWire],
    recipients: &[Uuid],
) -> SharingVersionWire {
    let mut digest = Sha256::new();
    digest.update(b"sharing-preview-v2");
    digest.update(topic_id.as_bytes());
    digest.update((selections.len() as u64).to_be_bytes());
    for selection in selections {
        let (kind, session_id, item_id) = match selection {
            ShareSelectionWire::Material { material_id } => (0, Uuid::nil(), *material_id),
            ShareSelectionWire::Insight {
                session_id,
                insight_id,
            } => (1, *session_id, *insight_id),
            ShareSelectionWire::Turn {
                session_id,
                turn_id,
            } => (2, *session_id, *turn_id),
            ShareSelectionWire::Summary {
                session_id,
                summary_id,
            } => (3, *session_id, *summary_id),
        };
        digest.update([kind]);
        digest.update(session_id.as_bytes());
        digest.update(item_id.as_bytes());
    }
    digest.update((recipients.len() as u64).to_be_bytes());
    for recipient in recipients {
        digest.update(recipient.as_bytes());
    }
    for (stream_id, version) in values {
        digest.update(stream_id.as_bytes());
        digest.update(version.to_be_bytes());
    }
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut token = String::with_capacity(64);
    for byte in digest.finalize() {
        token.push(char::from(HEX[usize::from(byte >> 4)]));
        token.push(char::from(HEX[usize::from(byte & 15)]));
    }
    SharingVersionWire { token }
}
fn version_wire(
    snapshot: &WorkbenchSnapshot,
    viewer: Uuid,
    values: &BTreeMap<Uuid, u64>,
    selections: &[ShareSelectionWire],
    recipients: &[Uuid],
) -> Vec<SharingVersionWire> {
    // Fixed-size commitments, never private stream identifiers or stream counts.
    vec![
        version_commitment(
            &versions(snapshot, viewer),
            snapshot.access.facts.topic_id,
            selections,
            recipients,
        ),
        version_commitment(
            values,
            snapshot.access.facts.topic_id,
            selections,
            recipients,
        ),
    ]
}
struct Selection {
    items: Vec<SharedItem>,
    labels: Vec<String>,
    expected: BTreeMap<Uuid, u64>,
    grant_materials: BTreeSet<Uuid>,
    excluded: SharingExcludedWire,
}
struct RenderedContent {
    wire: SharingContentWire,
    // Internal lineage follows rendered input order; never crosses the wire.
    input_materials: Vec<Option<Uuid>>,
    source: Option<(crate::AiSessionView, Uuid)>,
}
impl RenderedContent {
    fn reflect_stale(
        content: &mut SharingContentWire,
        impact: &Option<(super::ai_impact::AiImpact, Uuid)>,
    ) {
        // The reasons are the reader's: the deletion request is told only to
        // those who may ask about it, everyone else reads `SourceWithdrawn`.
        content.stale = impact
            .as_ref()
            .map(|(impact, output_id)| impact.shown_stale(*output_id))
            .unwrap_or_default();
        if let Some(answer) = &mut content.answer {
            answer.stale.clone_from(&content.stale);
        }
        // An output made from an original whose deletion was requested keeps
        // no text for any reader: the sharer's Q&A answer and summary text
        // and the inputs it names are dropped, whatever the reader may see.
        if impact
            .as_ref()
            .is_some_and(|(impact, output_id)| impact.withholds(*output_id))
        {
            content.answer = Some(ideapot_wire::AiAnswerWire::withheld(content.stale.clone()));
            content.inputs.clear();
        }
    }
}

pub struct SharingService {
    reads: Arc<dyn WorkbenchReadPort>,
    sessions: Arc<dyn AiSessionReadPort>,
    content: Arc<dyn ContentStorePort>,
}
impl SharingService {
    pub fn new(
        reads: Arc<dyn WorkbenchReadPort>,
        sessions: Arc<dyn AiSessionReadPort>,
        content: Arc<dyn ContentStorePort>,
    ) -> Self {
        Self {
            reads,
            sessions,
            content,
        }
    }
    async fn snapshot(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<WorkbenchSnapshot, SharingError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(SharingError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(principal, &snapshot.access).allowed
        {
            return Err(SharingError::NotFound);
        }
        Ok(snapshot)
    }
    /// The reader-aware judgment of the output a share's source names, read
    /// with the persisted administrators when the reader could be one.
    async fn reader_impact(
        &self,
        viewer: Uuid,
        snapshot: &WorkbenchSnapshot,
        source: &Option<(crate::AiSessionView, Uuid)>,
    ) -> Result<Option<(super::ai_impact::AiImpact, Uuid)>, SharingError> {
        match source {
            Some((session, output_id)) => Ok(Some((
                super::ai_impact::AiImpact::evaluate_for_reader(
                    viewer,
                    snapshot,
                    session,
                    self.reads.as_ref(),
                )
                .await?,
                *output_id,
            ))),
            None => Ok(None),
        }
    }
    async fn text(&self, reference: &ContentRef) -> Result<String, SharingError> {
        self.content
            .get(reference)
            .await?
            .ok_or(SharingError::Unavailable)
    }
    async fn select(
        &self,
        principal: Uuid,
        snapshot: &WorkbenchSnapshot,
        selections: &[ShareSelectionWire],
    ) -> Result<Selection, SharingError> {
        if selections.is_empty() {
            return Err(SharingError::Invalid(
                "Select at least one item to share.".into(),
            ));
        }
        let mut expected = versions(snapshot, principal);
        let mut items = Vec::new();
        let mut excluded = SharingExcludedWire::default();
        let mut labels = Vec::new();
        let mut grant_materials = BTreeSet::new();
        let mut sessions = BTreeMap::new();
        let mut unique = BTreeSet::new();
        for selection in selections {
            if !unique.insert(serde_json::to_vec(selection).map_err(|_| SharingError::Unavailable)?)
            {
                return Err(SharingError::Invalid("Select each item once.".into()));
            }
            let session_id = match selection {
                ShareSelectionWire::Material { material_id } => {
                    let item = material(snapshot, *material_id).ok_or(SharingError::NotFound)?;
                    if item.registered_by != principal
                        || item.audience != MaterialAudience::Registrant
                    {
                        return Err(SharingError::NotFound);
                    }
                    if super::workbench::Fold::from_snapshot(snapshot)
                        .materials
                        .get(material_id)
                        .is_some_and(|refs| refs.text_blocked())
                    {
                        return Err(SharingError::NotFound);
                    }
                    // A connector material is shareable only as a fetched,
                    // current, in-scope stored copy. Every other state is
                    // refused as an unselectable material, so a refusal
                    // reveals nothing beyond what the registrant already sees.
                    if item.connector.is_some() {
                        let fold = super::workbench::Fold::from_snapshot(snapshot);
                        let current = fold
                            .materials
                            .get(material_id)
                            .ok_or(SharingError::NotFound)?;
                        // The registrant owns the material, so the refusal may
                        // say what the connector flows already say: a stored
                        // copy that is corrupt is unavailable and one whose
                        // scope was revoked names that. Withdrawn and
                        // unconfirmed copies stay one uniform refusal.
                        if current.malformed() {
                            return Err(SharingError::Unavailable);
                        }
                        if current.unavailable() {
                            return Err(SharingError::NotFound);
                        }
                        if current.scope_revoked() {
                            return Err(SharingError::Invalid(
                                ideapot_wire::connector::ONLINE_IMPORT_SCOPE_REVOKED.into(),
                            ));
                        }
                        if current.excluded() {
                            return Err(SharingError::NotFound);
                        }
                        // A revocation committed after the preview is a stale
                        // preview, never a share under a revoked scope.
                        let scope_stream = ideapot_domain::connector::connector_scope_stream_id(
                            snapshot.access.facts.topic_id,
                        );
                        expected.insert(
                            scope_stream,
                            fold.versions
                                .get(&scope_stream)
                                .copied()
                                .unwrap_or_default(),
                        );
                    }
                    items.push(SharedItem::Material {
                        material_id: *material_id,
                    });
                    labels.push(String::new());
                    continue;
                }
                ShareSelectionWire::Insight { session_id, .. }
                | ShareSelectionWire::Turn { session_id, .. }
                | ShareSelectionWire::Summary { session_id, .. } => *session_id,
            };
            if let std::collections::btree_map::Entry::Vacant(entry) = sessions.entry(session_id) {
                let (facts, _) = self
                    .sessions
                    .session_facts(session_id)
                    .await?
                    .ok_or(SharingError::NotFound)?;
                if facts.topic_id != snapshot.access.facts.topic_id
                    || !AccessService::<dyn AccessReadPort>::session_decision(
                        principal,
                        &snapshot.access,
                        facts.owner_id,
                    )
                    .allowed
                {
                    return Err(SharingError::NotFound);
                }
                let session = self
                    .sessions
                    .session_content(session_id)
                    .await?
                    .ok_or(SharingError::NotFound)?;
                if session.state.owner_id != principal
                    || session.state.topic_id != snapshot.access.facts.topic_id
                {
                    return Err(SharingError::NotFound);
                }
                expected.insert(session_id, session.version);
                excluded.turns += session.turns.len();
                excluded.insights += session.insights.len();
                excluded.summaries += session.summaries.len();
                let impact = super::ai_impact::AiImpact::evaluate(principal, snapshot, &session);
                entry.insert((session, impact));
            }
            let (session, impact) = &sessions[&session_id];
            items.push(match selection {
                ShareSelectionWire::Insight { insight_id, .. } => {
                    let (ordinal, insight) = session
                        .insights
                        .iter()
                        .enumerate()
                        .find(|(_, item)| item.insight_id == *insight_id)
                        .ok_or(SharingError::NotFound)?;
                    labels.push(format!("Insight {}", ordinal + 1));
                    excluded.insights = excluded.insights.saturating_sub(1);
                    SharedItem::Insight {
                        session_id,
                        insight_id: *insight_id,
                        body: insight.body.clone(),
                    }
                }
                ShareSelectionWire::Turn { turn_id, .. } => {
                    let (ordinal, turn) = session
                        .turns
                        .iter()
                        .enumerate()
                        .find(|(_, item)| item.answer_ref.content_id == *turn_id)
                        .ok_or(SharingError::NotFound)?;
                    if impact.is_stale(turn.answer_ref.content_id) {
                        return Err(SharingError::Invalid(
                            "Evidence changed — regenerate stale Q&A before sharing.".into(),
                        ));
                    }
                    grant_materials.extend(
                        impact.potential_material_dependencies_for(&[turn.answer_ref.content_id]),
                    );
                    labels.push(format!("Q&A {}", ordinal + 1));
                    excluded.turns = excluded.turns.saturating_sub(1);
                    SharedItem::Turn {
                        session_id,
                        question: turn.question_ref.clone(),
                        answer: turn.answer_ref.clone(),
                    }
                }
                ShareSelectionWire::Summary { summary_id, .. } => {
                    let (ordinal, summary) = session
                        .summaries
                        .iter()
                        .enumerate()
                        .find(|(_, item)| item.summary_id == *summary_id)
                        .ok_or(SharingError::NotFound)?;
                    labels.push(format!("AI summary {}", ordinal + 1));
                    if !AccessService::<dyn AccessReadPort>::summary_inputs_visible(
                        principal,
                        snapshot,
                        principal,
                        &summary.materials,
                    ) {
                        return Err(SharingError::NotFound);
                    }
                    if impact.is_stale(summary.output.content_id) {
                        return Err(SharingError::Invalid(
                            "Evidence changed — regenerate stale summary before sharing.".into(),
                        ));
                    }
                    grant_materials.extend(
                        impact.potential_material_dependencies_for(&[summary.output.content_id]),
                    );
                    // Materials whose current version is unconfirmed are
                    // never derivative inputs (the workbench's judgment).
                    let fold = super::workbench::Fold::from_snapshot(snapshot);
                    if summary.materials.iter().any(|item| {
                        fold.materials
                            .get(&item.material_id)
                            .is_some_and(super::workbench::MaterialRefs::ai_excluded)
                    }) {
                        return Err(SharingError::NotFound);
                    }
                    excluded.summaries = excluded.summaries.saturating_sub(1);
                    let inputs = summary
                        .turns
                        .iter()
                        .cloned()
                        .map(|answer| DerivativeInput::Turn { answer })
                        .chain(
                            summary
                                .materials
                                .iter()
                                .map(|item| DerivativeInput::Material {
                                    material_id: item.material_id,
                                    version: item.version,
                                }),
                        )
                        .collect();
                    SharedItem::Summary {
                        session_id,
                        summary_id: *summary_id,
                        output: summary.output.clone(),
                        inputs,
                    }
                }
                ShareSelectionWire::Material { .. } => unreachable!(),
            });
        }
        Ok(Selection {
            items,
            labels,
            expected,
            grant_materials,
            excluded,
        })
    }
    async fn content(
        &self,
        principal: Uuid,
        snapshot: &WorkbenchSnapshot,
        sharer: Uuid,
        item: &SharedItem,
    ) -> Result<RenderedContent, SharingError> {
        let mut input_materials = Vec::new();
        let mut result = SharingContentWire {
            kind: String::new(),
            title: String::new(),
            author: handle(snapshot, sharer),
            body: String::new(),
            question: None,
            answer: None,
            inputs: Vec::new(),
            material_metadata: None,
            stale: Vec::new(),
        };
        // A copy does not grant access to its private session. Resolve the
        // immutable source internally and expose only viewer-authorized reasons.
        let identity = match item {
            SharedItem::Turn {
                session_id, answer, ..
            } => Some((*session_id, answer)),
            SharedItem::Summary {
                session_id, output, ..
            } => Some((*session_id, output)),
            SharedItem::Material { .. } | SharedItem::Insight { .. } => None,
        };
        let source = if let Some((session_id, output)) = identity {
            self.sessions
                .session_content(session_id)
                .await?
                .filter(|session| {
                    session.state.topic_id == snapshot.access.facts.topic_id
                        && session.state.owner_id == sharer
                        && match item {
                            SharedItem::Turn {
                                question, answer, ..
                            } => session.turns.iter().any(|turn| {
                                turn.question_ref == *question && turn.answer_ref == *answer
                            }),
                            SharedItem::Summary { summary_id, .. } => {
                                session.summaries.iter().any(|summary| {
                                    summary.summary_id == *summary_id && summary.output == *output
                                })
                            }
                            _ => false,
                        }
                })
                .map(|session| (session, output.content_id))
        } else {
            None
        };
        // An output made from an original whose deletion was requested keeps
        // no text for any reader, and its stored text may already be erased:
        // such a body is never read.
        let impact = self.reader_impact(principal, snapshot, &source).await?;
        let withheld = impact
            .as_ref()
            .is_some_and(|(impact, output_id)| impact.withholds(*output_id));
        match item {
            SharedItem::Material { material_id } => {
                let fold = super::workbench::Fold::from_snapshot(snapshot);
                let current = fold
                    .materials
                    .get(material_id)
                    .ok_or(SharingError::NotFound)?;
                if current.text_blocked() {
                    return Err(SharingError::NotFound);
                }
                let item = &current.registration;
                result.kind = "Material".into();
                result.title = self.text(&item.title).await?;
                result.body = self.text(&current.body).await?;
                // The same current body, channel and status S-05 shows.
                // Sharing later explicitly authorizes the revised material.
                let status = current.status().map_err(|_| SharingError::Unavailable)?;
                let source = current.current_connector().or(item.connector.as_ref());
                // The closed boundary of the stored copy, from the version
                // shown; nothing else of the connector source is exposed.
                let online_boundary = source.map(|source| match source.boundary {
                    crate::SourceBoundary::PublicWeb => SourceBoundaryWire::PublicWeb,
                    crate::SourceBoundary::ConnectionInternal => {
                        SourceBoundaryWire::ConnectionInternal
                    }
                    crate::SourceBoundary::PublicChannel => SourceBoundaryWire::PublicChannel,
                    crate::SourceBoundary::PrivateChannel => SourceBoundaryWire::PrivateChannel,
                });
                // What the copy covers, never who spoke or which connection.
                let conversation_scope =
                    match source.and_then(|source| source.conversation.as_ref()) {
                        Some(conversation) => Some(self.text(&conversation.label).await?),
                        None => None,
                    };
                result.material_metadata = Some(SharingMaterialMetadataWire {
                    original_location: match &item.original_location {
                        Some(reference) => self.text(reference).await?,
                        None => "Unknown".into(),
                    },
                    // The marker of the current version, shown only when it
                    // is a real ETag; a digest-derived one is not shared.
                    source_revision: match current.source_revision_ref(false) {
                        Some(reference) => self.text(reference).await?,
                        None => "Unknown".into(),
                    },
                    authored_at_micros: item.authored_at_micros,
                    channel: status.channel.into(),
                    extraction: status.extraction,
                    extraction_reason: status.extraction_reason,
                    unconfirmed: status.unconfirmed,
                    offline: match status.offline {
                        Some(record) => Some(OfflineMaterialWire {
                            kind: record.kind.into(),
                            participation_context: self.text(&record.participation_context).await?,
                            status: record.status.map(Into::into),
                        }),
                        None => None,
                    },
                    online_boundary,
                    conversation_scope,
                });
            }
            SharedItem::Insight { body, .. } => {
                result.kind = "Insight".into();
                result.title = "Insight".into();
                result.body = self.text(body).await?
            }
            SharedItem::Turn {
                question, answer, ..
            } => {
                result.kind = "Q&A".into();
                result.title = "Q&A".into();
                result.question = Some(self.text(question).await?);
                result.answer = Some(if withheld {
                    ideapot_wire::AiAnswerWire::withheld(Vec::new())
                } else {
                    self.answer(principal, snapshot, answer).await?
                })
            }
            SharedItem::Summary { output, inputs, .. } => {
                result.kind = "AI summary".into();
                result.title = "AI summary".into();
                result.answer = Some(if withheld {
                    ideapot_wire::AiAnswerWire::withheld(Vec::new())
                } else {
                    self.answer(principal, snapshot, output).await?
                });
                for input in inputs {
                    match input {
                        DerivativeInput::Turn { .. } => {
                            if principal == sharer {
                                result.inputs.push(SharingInputWire {
                                    title: "Selected Q&A".into(),
                                    allowed: true,
                                });
                                input_materials.push(None);
                            }
                        }
                        DerivativeInput::Material { material_id, .. } => {
                            if let Some(item) = material(snapshot, *material_id)
                                .filter(|_| !deletion_requested(snapshot, *material_id))
                            {
                                if AccessService::<dyn AccessReadPort>::material_visible(
                                    principal, snapshot, item,
                                ) {
                                    result.inputs.push(SharingInputWire {
                                        title: self.text(&item.title).await?,
                                        allowed: true,
                                    });
                                    input_materials.push(Some(*material_id));
                                }
                            }
                        }
                    }
                }
            }
        }
        RenderedContent::reflect_stale(&mut result, &impact);
        Ok(RenderedContent {
            wire: result,
            input_materials,
            source,
        })
    }
    async fn answer(
        &self,
        _principal: Uuid,
        snapshot: &WorkbenchSnapshot,
        reference: &ContentRef,
    ) -> Result<ideapot_wire::AiAnswerWire, SharingError> {
        let mut answer: ideapot_wire::AiAnswerWire =
            serde_json::from_str(&self.text(reference).await?)
                .map_err(|_| SharingError::Unavailable)?;
        filter_shared_answer(&mut answer, snapshot);
        Ok(answer)
    }
    fn recipients(
        principal: Uuid,
        snapshot: &WorkbenchSnapshot,
        ids: &[Uuid],
    ) -> Result<Vec<SharingRecipientWire>, SharingError> {
        let unique: BTreeSet<_> = ids.iter().copied().collect();
        if unique.len() != ids.len()
            || unique.iter().any(|id| {
                *id == principal
                    || !AccessService::<dyn AccessReadPort>::topic_decision(*id, &snapshot.access)
                        .allowed
            })
        {
            return Err(SharingError::Denied);
        }
        Ok(unique
            .into_iter()
            .map(|id| SharingRecipientWire {
                principal_id: id,
                handle: handle(snapshot, id),
            })
            .collect())
    }
    async fn blocks(
        &self,
        principal: Uuid,
        snapshot: &WorkbenchSnapshot,
        items: &[SharedItem],
        labels: &[String],
        recipients: &[Uuid],
    ) -> Result<Vec<SharingBlockWire>, SharingError> {
        let mut blocks = Vec::new();
        for (item_index, item) in items.iter().enumerate() {
            for recipient in recipients {
                let state = ShareState {
                    share: Some(sharing::ItemShared {
                        schema_version: 1,
                        share_id: Uuid::nil(),
                        topic_id: snapshot.access.facts.topic_id,
                        sharer: principal,
                        recipients: vec![*recipient],
                        item: item.clone(),
                    }),
                    stopped: false,
                };
                if !AccessService::<dyn AccessReadPort>::shared_item_visible(
                    *recipient, snapshot, &state,
                ) {
                    let mut titles = Vec::new();
                    if let SharedItem::Summary { inputs, .. } = item {
                        for input in inputs {
                            if let DerivativeInput::Material { material_id, .. } = input {
                                if let Some(source) = material(snapshot, *material_id) {
                                    if AccessService::<dyn AccessReadPort>::material_visible(
                                        principal, snapshot, source,
                                    ) && !AccessService::<dyn AccessReadPort>::material_visible(
                                        *recipient, snapshot, source,
                                    ) {
                                        titles.push(self.text(&source.title).await?)
                                    }
                                }
                            }
                        }
                    }
                    if titles.is_empty() {
                        titles.push("Selected input".into())
                    }
                    for title in titles {
                        blocks.push(SharingBlockWire {
                            recipient_id: *recipient,
                            recipient_handle: handle(snapshot, *recipient),
                            input_title: title,
                            item_title: labels[item_index].clone(),
                        })
                    }
                }
            }
        }
        Ok(blocks)
    }
    async fn stable(
        &self,
        principal: Uuid,
        snapshot: &WorkbenchSnapshot,
    ) -> Result<WorkbenchSnapshot, SharingError> {
        let current = self
            .snapshot(principal, snapshot.access.facts.topic_id)
            .await?;
        if versions(&current, principal) != versions(snapshot, principal) {
            return Err(SharingError::Conflict);
        }
        Ok(current)
    }
    /// Whether any selected output was made from an original whose deletion
    /// was requested, or any selected original has such a request, as of
    /// `snapshot`: a request that committed after the selection wins.
    async fn withheld_in(
        &self,
        principal: Uuid,
        snapshot: &WorkbenchSnapshot,
        items: &[SharedItem],
    ) -> Result<bool, SharingError> {
        let fold = super::workbench::Fold::from_snapshot(snapshot);
        for item in items {
            let (session_id, output) = match item {
                SharedItem::Material { .. } => {
                    if text_blocked(&fold, item) {
                        return Ok(true);
                    }
                    continue;
                }
                SharedItem::Insight { .. } => continue,
                SharedItem::Turn {
                    session_id, answer, ..
                } => (*session_id, answer.content_id),
                SharedItem::Summary {
                    session_id, output, ..
                } => (*session_id, output.content_id),
            };
            let session = self
                .sessions
                .session_content(session_id)
                .await?
                .ok_or(SharingError::NotFound)?;
            if super::ai_impact::AiImpact::evaluate(principal, snapshot, &session).withholds(output)
            {
                return Ok(true);
            }
        }
        Ok(false)
    }
    pub async fn preview(
        &self,
        principal: Uuid,
        request: SharingPreviewRequestWire,
    ) -> Result<SharingPreviewWire, SharingError> {
        self.preview_reflected(principal, request)
            .await
            .map(|(value, _)| value)
    }

    pub async fn preview_reflected(
        &self,
        principal: Uuid,
        request: SharingPreviewRequestWire,
    ) -> Result<(SharingPreviewWire, crate::LedgerPosition), SharingError> {
        let snapshot = self.snapshot(principal, request.topic_id).await?;
        let selection = self.select(principal, &snapshot, &request.items).await?;
        let recipients = Self::recipients(principal, &snapshot, &request.recipients)?;
        let mut content = Vec::new();
        for (index, item) in selection.items.iter().enumerate() {
            let mut entry = self
                .content(principal, &snapshot, principal, item)
                .await?
                .wire;
            if !selection.labels[index].is_empty() {
                entry.title = selection.labels[index].clone();
            }
            content.push(entry)
        }
        let blocks = self
            .blocks(
                principal,
                &snapshot,
                &selection.items,
                &selection.labels,
                &request.recipients,
            )
            .await?;
        self.stable(principal, &snapshot).await?;
        for (id, version) in &selection.expected {
            if *id != request.topic_id
                && !snapshot
                    .events
                    .iter()
                    .any(|event| event.header.stream_id == *id)
                && self.sessions.session_facts(*id).await?.map(|(_, v)| v) != Some(*version)
            {
                return Err(SharingError::Conflict);
            }
        }
        Ok((
            SharingPreviewWire {
                content,
                candidates: snapshot
                    .access
                    .facts
                    .members
                    .iter()
                    .filter(|id| **id != principal)
                    .map(|id| SharingRecipientWire {
                        principal_id: *id,
                        handle: handle(&snapshot, *id),
                    })
                    .collect(),
                recipients,
                excluded: selection.excluded,
                blocks,
                expected_versions: version_wire(
                    &snapshot,
                    principal,
                    &selection.expected,
                    &request.items,
                    &request.recipients,
                ),
            },
            snapshot.access.authorization_position,
        ))
    }
    pub async fn received(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<Vec<SharedItemWire>, SharingError> {
        self.received_reflected(principal, topic_id)
            .await
            .map(|(value, _)| value)
    }

    pub async fn received_reflected(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<(Vec<SharedItemWire>, crate::LedgerPosition), SharingError> {
        let snapshot = self.snapshot(principal, topic_id).await?;
        let mut result = Vec::new();
        let fold = super::workbench::Fold::from_snapshot(&snapshot);
        for state in AccessService::<dyn AccessReadPort>::sharing_states(&snapshot) {
            if let Some(share) = &state.share {
                if share.sharer != principal
                    && !text_blocked(&fold, &share.item)
                    && AccessService::<dyn AccessReadPort>::shared_item_visible(
                        principal, &snapshot, &state,
                    )
                {
                    let content = self
                        .content(principal, &snapshot, share.sharer, &share.item)
                        .await?;
                    result.push((
                        SharedItemWire {
                            share_id: share.share_id,
                            sharer: handle(&snapshot, share.sharer),
                            content: content.wire,
                        },
                        content.input_materials,
                        content.source,
                    ))
                }
            }
        }
        let current = self.snapshot(principal, topic_id).await?;
        let current_fold = super::workbench::Fold::from_snapshot(&current);
        let states = AccessService::<dyn AccessReadPort>::sharing_states(&current);
        let mut kept = Vec::with_capacity(result.len());
        for (mut item, input_materials, source) in result {
            let mut materials = input_materials.iter();
            item.content.inputs.retain(|_| {
                materials.next().is_some_and(|material_id| {
                    material_id.is_none_or(|id| {
                        !deletion_requested(&current, id)
                            && material(&current, id).is_some_and(|source| {
                                AccessService::<dyn AccessReadPort>::material_visible(
                                    principal, &current, source,
                                )
                            })
                    })
                })
            });
            let impact = self.reader_impact(principal, &current, &source).await?;
            RenderedContent::reflect_stale(&mut item.content, &impact);
            // A request that committed while the content was fetched wins:
            // the fetched title or body is dropped with the share.
            let still_shared = states.iter().any(|state| {
                state.share.as_ref().is_some_and(|share| {
                    share.share_id == item.share_id && !text_blocked(&current_fold, &share.item)
                }) && AccessService::<dyn AccessReadPort>::shared_item_visible(
                    principal, &current, state,
                )
            });
            if still_shared {
                kept.push(item);
            }
        }
        Ok((kept, current.access.authorization_position))
    }
    pub async fn own_shares(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<Vec<OwnShareWire>, SharingError> {
        self.own_shares_reflected(principal, topic_id)
            .await
            .map(|(value, _)| value)
    }

    pub async fn own_shares_reflected(
        &self,
        principal: Uuid,
        topic_id: Uuid,
    ) -> Result<(Vec<OwnShareWire>, crate::LedgerPosition), SharingError> {
        let snapshot = self.snapshot(principal, topic_id).await?;
        let mut result = Vec::new();
        let fold = super::workbench::Fold::from_snapshot(&snapshot);
        for state in AccessService::<dyn AccessReadPort>::sharing_states(&snapshot) {
            if let Some(share) = &state.share {
                if share.sharer == principal && !state.stopped {
                    // Revocable shares remain listed without inaccessible derivative content.
                    let blocked = text_blocked(&fold, &share.item);
                    let content = if blocked {
                        SharingContentWire {
                            kind: "Material".into(),
                            title: String::new(),
                            author: handle(&snapshot, principal),
                            body: String::new(),
                            question: None,
                            answer: None,
                            inputs: Vec::new(),
                            material_metadata: None,
                            stale: Vec::new(),
                        }
                    } else if AccessService::<dyn AccessReadPort>::shared_item_visible(
                        principal, &snapshot, &state,
                    ) {
                        self.content(principal, &snapshot, principal, &share.item)
                            .await?
                            .wire
                    } else {
                        SharingContentWire{kind:"AI summary".into(),title:"Unavailable summary".into(),author:handle(&snapshot,principal),body:"This summary is unavailable because you can no longer access one of its inputs.".into(),question:None,answer:None,inputs:Vec::new(),material_metadata:None,stale:Vec::new()}
                    };
                    result.push(OwnShareWire {
                        share_id: share.share_id,
                        content,
                        unavailable: blocked.then_some(OwnShareUnavailableWire::MaterialText),
                        recipients: share
                            .recipients
                            .iter()
                            .filter(|id| snapshot.access.facts.members.contains(id))
                            .map(|id| SharingRecipientWire {
                                principal_id: *id,
                                handle: handle(&snapshot, *id),
                            })
                            .collect(),
                    })
                }
            }
        }
        self.stable(principal, &snapshot).await?;
        Ok((result, snapshot.access.authorization_position))
    }
}
fn principal_id(principal: &Principal) -> Result<Uuid, SharingError> {
    principal
        .actor
        .id
        .parse()
        .map_err(|_| SharingError::NotFound)
}
fn recorded(
    event: DomainEvent,
    stream_id: Uuid,
    principal: &Principal,
    ids: &dyn IdPort,
    clock: &dyn ClockPort,
    command_id: Uuid,
) -> RecordedDomainEvent {
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ids.next_event_id(),
            causation_id: command_id,
            correlation_id: command_id,
            actor: principal.actor.clone(),
            recorded_at: clock.now_micros(),
            stream_id,
            payload: crate::canonicalize(&event),
        },
        event,
    }
}
/// The ports a share command reads and commits through.
#[derive(Clone)]
pub struct ShareItemsPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: Arc<dyn WorkbenchReadPort>,
    pub sessions: Arc<dyn AiSessionReadPort>,
    pub content: Arc<dyn ContentStorePort>,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}
pub async fn handle_share_items(
    ports: ShareItemsPorts<'_>,
    principal: &Principal,
    request: ShareItemsWire,
) -> Result<Vec<Uuid>, SharingError> {
    let ShareItemsPorts {
        commit,
        reads,
        sessions,
        content,
        ids,
        clock,
    } = ports;
    let owner = principal_id(principal)?;
    let digest: [u8; 32] =
        Sha256::digest(serde_json::to_vec(&request).map_err(|_| SharingError::Unavailable)?).into();
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "ShareItems".into(),
        scope_marker: request.topic_id.to_string(),
        key: request.command_id,
    };
    let _guard = commit.acquire_command_guard(&key).await?;
    if let Some(receipt) = commit.lookup_idempotent(&key, digest).await? {
        return serde_json::from_slice(&receipt.result_bytes)
            .map_err(|_| SharingError::Unavailable);
    }
    let service = SharingService::new(reads, sessions, content);
    let snapshot = service.snapshot(owner, request.topic_id).await?;
    // Preview tokens bind the authorization dependencies before evaluating
    // the current request, so a revoked grant is a stale preview, not a new denial.
    if request.expected_versions.first()
        != Some(&version_commitment(
            &versions(&snapshot, owner),
            request.topic_id,
            &request.items,
            &request.recipients,
        ))
    {
        return Err(SharingError::Conflict);
    }
    SharingService::recipients(owner, &snapshot, &request.recipients)?;
    if request.recipients.is_empty() {
        return Err(SharingError::Denied);
    }
    let selection = service.select(owner, &snapshot, &request.items).await?;
    if !service
        .blocks(
            owner,
            &snapshot,
            &selection.items,
            &selection.labels,
            &request.recipients,
        )
        .await?
        .is_empty()
    {
        return Err(SharingError::Denied);
    }
    if request.expected_versions
        != version_wire(
            &snapshot,
            owner,
            &selection.expected,
            &request.items,
            &request.recipients,
        )
    {
        return Err(SharingError::Conflict);
    }
    let current = service.stable(owner, &snapshot).await?;
    if service
        .withheld_in(owner, &current, &selection.items)
        .await?
    {
        return Err(SharingError::Conflict);
    }
    let mut expected = selection.expected;
    let mut events = Vec::new();
    let mut result = Vec::new();
    for item in selection.items {
        let share_id = ids.next_uuid();
        let event = sharing::decide_share(
            &ShareState::default(),
            sharing::ShareItems {
                share_id,
                topic_id: request.topic_id,
                sharer: owner,
                recipients: request.recipients.clone(),
                item,
            },
        )
        .map_err(|_| SharingError::Denied)?;
        expected.insert(share_id, 0);
        events.push(recorded(
            DomainEvent::ItemShared(event),
            share_id,
            principal,
            ids,
            clock,
            key.key,
        ));
        result.push(share_id)
    }
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: (!selection.grant_materials.is_empty()).then(|| {
                crate::TopicSnapshotGuard::material_grants(
                    request.topic_id,
                    snapshot.access.authorization_position,
                    owner,
                    selection.grant_materials,
                )
            }),
            expected_versions: expected
                .into_iter()
                .map(|(stream_id, version)| ExpectedStreamVersion { stream_id, version })
                .collect(),
            events,
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: serde_json::to_vec(&result).map_err(|_| SharingError::Unavailable)?,
            },
        })
        .await?;
    serde_json::from_slice(&receipt.result_bytes).map_err(|_| SharingError::Unavailable)
}
/// The ports a stop-sharing command reads and commits through.
#[derive(Clone)]
pub struct StopSharingPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub reads: Arc<dyn WorkbenchReadPort>,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}
pub async fn handle_stop_sharing(
    ports: StopSharingPorts<'_>,
    principal: &Principal,
    request: StopSharingWire,
) -> Result<Vec<Uuid>, SharingError> {
    let StopSharingPorts {
        commit,
        reads,
        ids,
        clock,
    } = ports;
    let owner = principal_id(principal)?;
    let digest: [u8; 32] =
        Sha256::digest(serde_json::to_vec(&request).map_err(|_| SharingError::Unavailable)?).into();
    let key = IdempotencyKey {
        principal_id: owner,
        command_type: "StopSharing".into(),
        scope_marker: request.topic_id.to_string(),
        key: request.command_id,
    };
    let _guard = commit.acquire_command_guard(&key).await?;
    if let Some(receipt) = commit.lookup_idempotent(&key, digest).await? {
        return serde_json::from_slice(&receipt.result_bytes)
            .map_err(|_| SharingError::Unavailable);
    }
    let snapshot = reads
        .workbench_snapshot(request.topic_id)
        .await?
        .ok_or(SharingError::NotFound)?;
    if !AccessService::<dyn AccessReadPort>::topic_decision(owner, &snapshot.access).allowed {
        return Err(SharingError::NotFound);
    }
    let state = AccessService::<dyn AccessReadPort>::sharing_states(&snapshot)
        .into_iter()
        .find(|state| {
            state
                .share
                .as_ref()
                .is_some_and(|share| share.share_id == request.share_id)
        })
        .ok_or(SharingError::NotFound)?;
    let event = sharing::decide_stop(
        &state,
        sharing::StopSharing {
            share_id: request.share_id,
            topic_id: request.topic_id,
            stopped_by: owner,
        },
    )
    .map_err(|_| SharingError::Denied)?;
    let all_versions = versions(&snapshot, owner);
    let result = vec![request.share_id];
    let receipt = commit
        .commit(CommitBatch {
            topic_guard: None,
            expected_versions: vec![
                ExpectedStreamVersion {
                    stream_id: request.topic_id,
                    version: snapshot.access.facts.version,
                },
                ExpectedStreamVersion {
                    stream_id: request.share_id,
                    version: *all_versions
                        .get(&request.share_id)
                        .ok_or(SharingError::NotFound)?,
                },
            ],
            events: vec![recorded(
                DomainEvent::ShareStopped(event),
                request.share_id,
                principal,
                ids,
                clock,
                key.key,
            )],
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: serde_json::to_vec(&result).map_err(|_| SharingError::Unavailable)?,
            },
        })
        .await?;
    serde_json::from_slice(&receipt.result_bytes).map_err(|_| SharingError::Unavailable)
}

/// Preserve S-04 presentation boundaries for every read-time use of a shared turn.
pub(crate) fn filter_shared_answer(
    answer: &mut ideapot_wire::AiAnswerWire,
    snapshot: &WorkbenchSnapshot,
) {
    // Missing-perspective metadata is filtered to records present in this topic snapshot.
    let claims: BTreeSet<_> = snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::ClaimRecorded(item) => Some(item.claim_id.to_string()),
            _ => None,
        })
        .collect();
    let invariants: BTreeSet<_> = snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::TopicInvariantProposed(item) => Some(item.invariant_id.to_string()),
            _ => None,
        })
        .collect();
    let objections: BTreeSet<_> = snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::ObjectionRaised(item) if claims.contains(&item.claim_id.to_string()) => {
                Some(item.objection_id.to_string())
            }
            _ => None,
        })
        .collect();
    answer
        .partial_perspective
        .missing
        .retain(|missing| match &missing.target {
            ideapot_wire::PerspectiveTargetWire::Claim { id } => claims.contains(id),
            ideapot_wire::PerspectiveTargetWire::Invariant { id } => invariants.contains(id),
            ideapot_wire::PerspectiveTargetWire::Objection { id } => objections.contains(id),
            ideapot_wire::PerspectiveTargetWire::Disputes { from, to } => {
                claims.contains(from) && claims.contains(to)
            }
        });
    // Inaccessible-input counts belong to the private generation recipient, not a new reader.
    answer.inaccessible_evidence_count = 0;
    // Stored bytes never authorize stale reasons for a different viewer.
    answer.stale.clear();
}
