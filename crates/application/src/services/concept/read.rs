// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::impact::{ConceptImpact, CorrectionReach, DecisionReach};
use super::sources::Candidates;
use super::targets::{Targets, VisibleLinks};
use crate::services::client_relay::fold_client_relay;
use crate::services::context_reason::{self, excerpt};
use crate::services::impact::{change_row_anchor, reconsideration_join, CachedContent};
use crate::services::premise;
use crate::services::reconsideration::{fold_reconsiderations, reconsideration_views};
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
    ConceptStatementCandidateWire, ConceptWire, ConceptsWire, CorrectionClaimWire,
    CorrectionDecisionWire, CorrectionDependentWire, CorrectionImpactWire, CorrectionStatementWire,
    ImpactClaimReviewWire, ImpactReconsiderationWire, LinkVersionWire, MeaningEndWire,
    MeaningLinkWire, MeaningVersionWire, MeaningWire, RelationTypeWire, RelationVersionWire,
    RelationWire, RetractionWire,
};
use std::collections::BTreeMap;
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
        let impact = ConceptImpact::of(&snapshot)?;
        let state = &impact.state;
        let fold = Fold::from_snapshot(&snapshot);
        let relay = fold_client_relay(&snapshot)?;
        let candidates = Candidates::of(viewer, &snapshot, &fold, &relay);
        let cache = CachedContent::new(self.content.as_ref());
        let content: &dyn ContentStorePort = &cache;
        let targets = Targets::of(&snapshot, &fold, &relay)?;
        // The assessment's future is large: boxed, it sits on the heap, not in
        // this read's stack frame (a debug build nests many reads deep).
        let corrections = Box::pin(Corrections::of(
            viewer, &snapshot, content, &impact, &targets,
        ))
        .await?;

        let mut concepts = Vec::with_capacity(state.concepts.len());
        for record in &state.concepts {
            let mut meanings = Vec::with_capacity(record.meanings.len());
            for meaning in &record.meanings {
                let mut previous = Vec::with_capacity(meaning.earlier.len());
                for version in meaning.earlier.iter().rev() {
                    previous.push(
                        version_wire(
                            content,
                            &snapshot,
                            &candidates,
                            &relay,
                            version,
                            corrections.get(record.concept, meaning.meaning, version.version),
                        )
                        .await?,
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
                        corrections.get(record.concept, meaning.meaning, meaning.current.version),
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
        let mut relations = Vec::with_capacity(state.relations.len());
        for record in &state.relations {
            relations.push(relation_wire(content, &snapshot, &candidates, &relay, record).await?);
        }
        let visible = VisibleLinks::of(state, &targets)?;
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
    correction_impact: Option<CorrectionImpactWire>,
) -> Result<MeaningVersionWire, WorkbenchError> {
    Ok(MeaningVersionWire {
        version: version.version,
        text: body(content, &version.text).await?,
        recorded_by: member_name(snapshot, version.author),
        reason: optional_body(content, version.reason.as_ref()).await?,
        sources: visible_sources(content, candidates, relay, &version.sources).await?,
        correction_impact,
    })
}

/// What every correction of the topic reached, as the viewer reads it, built
/// once per read from the one snapshot: the claims by this read's numbers,
/// the generated draft parts, the recorded change (S-09 row) and the
/// reconsideration of each correction. A correction's assessment that cannot
/// be made fails the read; it is never shown as "no impact".
struct Corrections {
    by_version: BTreeMap<(u64, u64, u64), CorrectionImpactWire>,
}

impl Corrections {
    async fn of(
        viewer: Uuid,
        snapshot: &WorkbenchSnapshot,
        content: &dyn ContentStorePort,
        impact: &ConceptImpact,
        targets: &Targets<'_>,
    ) -> Result<Self, WorkbenchError> {
        let mut by_version = BTreeMap::new();
        if impact.corrections.is_empty() {
            return Ok(Self { by_version });
        }
        let premises = premise::recorded_changes(snapshot);
        let mut rows: BTreeMap<Uuid, u64> = BTreeMap::new();
        for cause in context_reason::causes_since(viewer, snapshot, &premises, 0, None)
            .into_iter()
            .filter(|cause| cause.valid())
        {
            rows.entry(cause.event_id())
                .and_modify(|first| *first = (*first).min(cause.topic_version))
                .or_insert(cause.topic_version);
        }
        let (_, reconsiderations) = fold_reconsiderations(snapshot)?;
        let views = if impact
            .corrections
            .iter()
            .any(|correction| rows.contains_key(&correction.event_id))
        {
            Box::pin(reconsideration_views(
                viewer,
                snapshot,
                content,
                &reconsiderations,
            ))
            .await?
        } else {
            Vec::new()
        };
        // Only a correction whose links reach a claim, the decision wording or
        // the official record can reach a generated draft part; a topic with
        // none asks the generated stream nothing.
        let drafts = if impact
            .corrections
            .iter()
            .any(|correction| correction.reach.links_decision_context())
        {
            Box::pin(crate::services::artifact_generated::for_review(
                viewer,
                snapshot,
                content,
                &premises,
                &reconsiderations,
                impact,
            ))
            .await
        } else {
            crate::services::artifact_generated::ReviewDrafts::default()
        };
        for correction in &impact.corrections {
            let wire =
                correction_wire(content, impact, targets, correction, &rows, &views, &drafts)
                    .await?;
            by_version.insert(
                (correction.concept, correction.meaning, correction.version),
                wire,
            );
        }
        Ok(Self { by_version })
    }

    fn get(&self, concept: u64, meaning: u64, version: u64) -> Option<CorrectionImpactWire> {
        self.by_version.get(&(concept, meaning, version)).cloned()
    }
}

async fn correction_wire(
    content: &dyn ContentStorePort,
    impact: &ConceptImpact,
    targets: &Targets<'_>,
    correction: &CorrectionReach,
    rows: &BTreeMap<Uuid, u64>,
    views: &[crate::services::reconsideration::ReconsiderationView],
    drafts: &crate::services::artifact_generated::ReviewDrafts,
) -> Result<CorrectionImpactWire, WorkbenchError> {
    let reach = &correction.reach;
    let mut claims = Vec::with_capacity(reach.claims.len());
    for (claim_id, linked_version) in &reach.claims {
        // A claim a link names that this snapshot cannot find is a storage
        // fault, never a hidden row.
        let candidate = targets
            .claim(*claim_id)
            .ok_or(WorkbenchError::Unavailable)?;
        let linked = targets
            .linked(
                content,
                &ideapot_domain::concept::LinkTarget::Claim {
                    claim_id: *claim_id,
                    version: *linked_version,
                },
            )
            .await?;
        // The review the correction asked of the claim: done by a review
        // after it, still open while a link to an earlier version stands,
        // and not asked at all once the link was relinked or retracted.
        let review = if impact.reviewed_since(*claim_id, correction.position) {
            ImpactClaimReviewWire::ReviewedSince
        } else if impact.link_pending(
            *claim_id,
            (correction.concept, correction.meaning),
            correction.version,
        ) {
            ImpactClaimReviewWire::ReviewNeeded
        } else {
            ImpactClaimReviewWire::NotApplicable
        };
        claims.push(CorrectionClaimWire {
            claim: candidate.handle,
            linked_version: *linked_version,
            text: excerpt(&body(content, &candidate.refs.current.body).await?),
            epistemic_state: linked.epistemic_state,
            condition: linked.condition,
            review,
        });
    }
    claims.sort_by_key(|claim| claim.claim);
    let row = rows.get(&correction.event_id).copied();
    Ok(CorrectionImpactWire {
        decision: match correction.reach.decision {
            DecisionReach::Reached { .. } => CorrectionDecisionWire::Reached,
            DecisionReach::Undetermined => CorrectionDecisionWire::Undetermined,
            DecisionReach::None => CorrectionDecisionWire::NotReached,
        },
        claims,
        wordings: reach.wordings.clone(),
        officials: reach.officials.clone(),
        statements: reach
            .statements
            .iter()
            .map(|(statement, version)| CorrectionStatementWire {
                statement: *statement,
                version: *version,
            })
            .collect(),
        dependent_meanings: reach
            .dependents
            .iter()
            .map(|(concept, meaning)| CorrectionDependentWire {
                concept: *concept,
                meaning: *meaning,
            })
            .collect(),
        generated_drafts: drafts
            .rows
            .iter()
            .filter(|(event_id, _)| *event_id == correction.event_id)
            .map(|(_, wire)| wire.clone())
            .collect(),
        generated_drafts_unavailable: drafts.unavailable,
        reconsideration: row.and_then(|_| -> Option<ImpactReconsiderationWire> {
            reconsideration_join(views, correction.event_id)
        }),
        change_anchor: row.map(change_row_anchor),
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
