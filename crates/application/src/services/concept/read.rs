// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::fold_concepts;
use super::sources::Candidates;
use super::targets::{Targets, VisibleLinks};
use crate::services::client_relay::fold_client_relay;
use crate::services::impact::CachedContent;
use crate::services::workbench::{Fold, WorkbenchError};
use crate::services::{member_name, recheck_topic_access};
use crate::{
    AccessReadPort, AccessService, ClockPort, ContentRef, ContentStorePort, LedgerPosition, Uuid,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::concept::{
    ConceptSource, LinkRecord, LinkVersion, MeaningEnd, MeaningVersion, RelationRecord,
    RelationType, RelationVersion, Retraction,
};
use ideapot_wire::{
    ConceptMaterialCandidateWire, ConceptSourceKindWire, ConceptSourceWire,
    ConceptStatementCandidateWire, ConceptWire, ConceptsWire, LinkVersionWire, MeaningEndWire,
    MeaningLinkWire, MeaningVersionWire, MeaningWire, RelationTypeWire, RelationVersionWire,
    RelationWire, RetractionWire,
};
use std::sync::Arc;

pub struct ConceptService {
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    clock: Arc<dyn ClockPort>,
}

/// The body a stored reference names; a missing one is a storage fault and
/// fails the whole read, never an empty text.
pub(super) async fn body(
    content: &dyn ContentStorePort,
    reference: &ContentRef,
) -> Result<String, WorkbenchError> {
    content
        .get(reference)
        .await?
        .ok_or(WorkbenchError::Unavailable)
}

impl ConceptService {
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

    /// One snapshot, authorized (`not found` for a non-member or a missing
    /// topic alike), the concept stream folded, the viewer's candidates and
    /// the visibility of every cited source judged on it, each body read once
    /// (a missing one fails the read), and a final light access recheck at the
    /// snapshot's topic version. Names are current handles or `a former
    /// member`. A cited source the viewer cannot use now (another member's
    /// private material, a withdrawn, lost or unconfirmed one) is left out of
    /// every version without a placeholder, a count or a number, so a
    /// viewer's DTO differs from another's only by the sources and candidates
    /// that viewer may use. Carries no member, account, material, event or
    /// content id; the clock is read once, for `read_at_micros` alone.
    pub async fn read_reflected(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(ConceptsWire, LedgerPosition), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot.access).allowed {
            return Err(WorkbenchError::NotFound);
        }
        let state = fold_concepts(&snapshot)?;
        let fold = Fold::from_snapshot(&snapshot);
        let relay = fold_client_relay(&snapshot)?;
        let candidates = Candidates::of(viewer, &snapshot, &fold, &relay);
        let cache = CachedContent::new(self.content.as_ref());
        let content: &dyn ContentStorePort = &cache;

        let mut concepts = Vec::with_capacity(state.concepts.len());
        for record in &state.concepts {
            let mut meanings = Vec::with_capacity(record.meanings.len());
            for meaning in &record.meanings {
                let mut previous = Vec::with_capacity(meaning.earlier.len());
                for version in meaning.earlier.iter().rev() {
                    previous.push(
                        version_wire(content, &snapshot, &candidates, &relay, version).await?,
                    );
                }
                meanings.push(MeaningWire {
                    meaning: meaning.meaning,
                    current: version_wire(
                        content,
                        &snapshot,
                        &candidates,
                        &relay,
                        &meaning.current,
                    )
                    .await?,
                    previous,
                });
            }
            concepts.push(ConceptWire {
                concept: record.concept,
                term: body(content, &record.term).await?,
                recorded_by: member_name(&snapshot, record.created_by),
                meanings,
            });
        }
        let targets = Targets::of(&snapshot, &fold, &relay)?;
        let mut relations = Vec::with_capacity(state.relations.len());
        for record in &state.relations {
            relations.push(relation_wire(content, &snapshot, &candidates, &relay, record).await?);
        }
        let visible = VisibleLinks::of(&state, &targets)?;
        let mut links = Vec::with_capacity(visible.rows.len());
        for (handle, record) in &visible.rows {
            links.push(
                link_wire(
                    content,
                    &snapshot,
                    &candidates,
                    &relay,
                    &targets,
                    *handle,
                    record,
                )
                .await?,
            );
        }
        let target_candidates = targets.candidates(content).await?;
        let mut material_candidates = Vec::with_capacity(candidates.materials.len());
        for candidate in &candidates.materials {
            material_candidates.push(ConceptMaterialCandidateWire {
                handle: candidate.handle,
                title: body(content, &candidate.refs.registration.title).await?,
                version: candidate.version,
            });
        }
        let statement_candidates = candidates
            .statements
            .iter()
            .map(|(statement, version)| ConceptStatementCandidateWire {
                statement: *statement,
                version: *version,
            })
            .collect();
        let topic_version = snapshot.access.facts.version;
        recheck_topic_access(&self.access, viewer, topic_id, topic_version).await?;
        Ok((
            ConceptsWire {
                schema_version: 1,
                topic_version,
                read_at_micros: self.clock.now_micros(),
                candidate_snapshot: candidates.snapshot,
                concepts,
                material_candidates,
                statement_candidates,
                relations,
                links,
                link_snapshot: visible.snapshot,
                target_snapshot: targets.snapshot,
                target_candidates,
            },
            snapshot.access.authorization_position,
        ))
    }
}

/// The sources of one version the viewer may use now, in the order the
/// recorder chose; a source the viewer cannot use is left out with no
/// placeholder, no count and no number.
async fn visible_sources(
    content: &dyn ContentStorePort,
    candidates: &Candidates<'_>,
    relay: &ideapot_domain::client_relay::ClientRelayState,
    sources: &[ConceptSource],
) -> Result<Vec<ConceptSourceWire>, WorkbenchError> {
    let mut visible = Vec::new();
    for source in sources {
        match source {
            ConceptSource::ClientStatement {
                statement,
                version: cited,
            } => {
                if let Some(record) = relay.statement(*statement) {
                    visible.push(ConceptSourceWire {
                        kind: ConceptSourceKindWire::Statement,
                        handle: *statement,
                        title: None,
                        version: *cited,
                        current_version: record.version,
                    });
                }
            }
            ConceptSource::Material {
                material_id,
                version: cited,
            } => {
                if let Some(candidate) = candidates.material(*material_id) {
                    visible.push(ConceptSourceWire {
                        kind: ConceptSourceKindWire::Material,
                        handle: candidate.handle,
                        title: Some(body(content, &candidate.refs.registration.title).await?),
                        version: *cited,
                        current_version: candidate.version,
                    });
                }
            }
        }
    }
    Ok(visible)
}

pub(super) async fn optional_body(
    content: &dyn ContentStorePort,
    reference: Option<&ContentRef>,
) -> Result<Option<String>, WorkbenchError> {
    match reference {
        Some(reference) => Ok(Some(body(content, reference).await?)),
        None => Ok(None),
    }
}

/// One version as the viewer sees it: the shared text, reason and recorder,
/// and only the sources the viewer may use now.
async fn version_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    candidates: &Candidates<'_>,
    relay: &ideapot_domain::client_relay::ClientRelayState,
    version: &MeaningVersion,
) -> Result<MeaningVersionWire, WorkbenchError> {
    Ok(MeaningVersionWire {
        version: version.version,
        text: body(content, &version.text).await?,
        recorded_by: member_name(snapshot, version.author),
        reason: optional_body(content, version.reason.as_ref()).await?,
        sources: visible_sources(content, candidates, relay, &version.sources).await?,
    })
}

fn end_wire(end: MeaningEnd) -> MeaningEndWire {
    MeaningEndWire {
        concept: end.concept,
        meaning: end.meaning,
        version: end.version,
    }
}

fn type_wire(relation_type: RelationType) -> RelationTypeWire {
    match relation_type {
        RelationType::DependsOn => RelationTypeWire::DependsOn,
        RelationType::Disputes => RelationTypeWire::Disputes,
        RelationType::RelatedTo => RelationTypeWire::RelatedTo,
    }
}

async fn retraction_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    retraction: &Retraction,
) -> Result<RetractionWire, WorkbenchError> {
    Ok(RetractionWire {
        version: retraction.version,
        recorded_by: member_name(snapshot, retraction.author),
        reason: body(content, &retraction.reason).await?,
    })
}

async fn relation_version_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    candidates: &Candidates<'_>,
    relay: &ideapot_domain::client_relay::ClientRelayState,
    version: &RelationVersion,
) -> Result<RelationVersionWire, WorkbenchError> {
    Ok(RelationVersionWire {
        version: version.version,
        from: end_wire(version.from),
        to: end_wire(version.to),
        relation_type: type_wire(version.relation_type),
        condition: optional_body(content, version.condition.as_ref()).await?,
        recorded_by: member_name(snapshot, version.author),
        reason: optional_body(content, version.reason.as_ref()).await?,
        sources: visible_sources(content, candidates, relay, &version.sources).await?,
    })
}

/// One relation: shared topic content for every member, whose sources alone
/// depend on the viewer.
async fn relation_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    candidates: &Candidates<'_>,
    relay: &ideapot_domain::client_relay::ClientRelayState,
    record: &RelationRecord,
) -> Result<RelationWire, WorkbenchError> {
    let mut previous = Vec::with_capacity(record.earlier.len());
    for version in record.earlier.iter().rev() {
        previous.push(relation_version_wire(content, snapshot, candidates, relay, version).await?);
    }
    Ok(RelationWire {
        relation: record.relation,
        recorded_by: member_name(snapshot, record.created_by()),
        current: relation_version_wire(content, snapshot, candidates, relay, &record.current)
            .await?,
        previous,
        retracted: match &record.retracted {
            Some(retraction) => Some(retraction_wire(content, snapshot, retraction).await?),
            None => None,
        },
    })
}

async fn link_version_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    candidates: &Candidates<'_>,
    relay: &ideapot_domain::client_relay::ClientRelayState,
    targets: &Targets<'_>,
    version: &LinkVersion,
) -> Result<LinkVersionWire, WorkbenchError> {
    Ok(LinkVersionWire {
        version: version.version,
        meaning: end_wire(version.meaning),
        target: targets.linked(content, &version.target).await?,
        condition: optional_body(content, version.condition.as_ref()).await?,
        recorded_by: member_name(snapshot, version.author),
        reason: optional_body(content, version.reason.as_ref()).await?,
        sources: visible_sources(content, candidates, relay, &version.sources).await?,
    })
}

/// One link the viewer may see (every version's target was found in the
/// snapshot), numbered for this read.
async fn link_wire(
    content: &dyn ContentStorePort,
    snapshot: &WorkbenchSnapshot,
    candidates: &Candidates<'_>,
    relay: &ideapot_domain::client_relay::ClientRelayState,
    targets: &Targets<'_>,
    handle: u64,
    record: &LinkRecord,
) -> Result<MeaningLinkWire, WorkbenchError> {
    let mut previous = Vec::with_capacity(record.earlier.len());
    for version in record.earlier.iter().rev() {
        previous
            .push(link_version_wire(content, snapshot, candidates, relay, targets, version).await?);
    }
    Ok(MeaningLinkWire {
        link: handle,
        recorded_by: member_name(snapshot, record.created_by()),
        current: link_version_wire(
            content,
            snapshot,
            candidates,
            relay,
            targets,
            &record.current,
        )
        .await?,
        previous,
        retracted: match &record.retracted {
            Some(retraction) => Some(retraction_wire(content, snapshot, retraction).await?),
            None => None,
        },
    })
}
