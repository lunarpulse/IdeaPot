// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The common-visible inputs of one PRD draft, collected from ONE workbench
//! snapshot, and the lineage they produce. The generation command and the
//! read both call [`collect`], and the renderer is fed the same
//! [`Collected`], so the body and its lineage cannot diverge and the read
//! recomputes the lineage of the current snapshot with no body read.
//!
//! Only inputs every current topic member may see are collected: the official
//! record, the premise chain of its wording, `TopicMembers` materials that are
//! neither withdrawn nor access-lost, and the public objections, disputes and
//! conditional claims. Registrant, Only-me, private-session and partially
//! shared inputs leave no trace here: no reference, title, count or omission.
use super::super::official::CurrentOfficial;
use super::super::premise::premise_graph;
use super::super::workbench::{objection_models, Fold, WorkbenchError};
use crate::{
    AccessReadPort, AccessService, ContentRef, DomainEvent, DraftSection, EpistemicState,
    LineageEntry, LineageSource, LineageState, MaterialAudience, ObjectionStatus, OmissionKind,
    Uuid, WorkbenchSnapshot,
};
use ideapot_domain::{agreement::decision_stream_id, claim::RelationKind};
use std::collections::{BTreeMap, BTreeSet};

/// Most open points (objections, disputes, conditional claims) one draft
/// lists; the rest are recorded as an `OpenPoints` omission with the count.
pub(super) const MAX_OPEN_POINTS: usize = 32;

/// The official record a draft is based on, with the person references that
/// stay in lineage.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct OfficialInput {
    pub(super) event_id: Uuid,
    pub(super) official_version: u64,
    pub(super) wording_version: u64,
    pub(super) topic_version: u64,
    pub(super) wording: ContentRef,
    pub(super) conditions: Option<ContentRef>,
    pub(super) uncertainty: Option<ContentRef>,
    /// Member and statement of each agreement, in the record's order.
    pub(super) agreements: Vec<(Uuid, Uuid)>,
    pub(super) officialized_by: Uuid,
}

/// A material a chain claim cites, common-visible now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct EvidenceItem {
    pub(super) material: Uuid,
    /// The cited version.
    pub(super) version: u64,
    pub(super) title: ContentRef,
    /// The latest registration or revision of the material.
    pub(super) event_id: Uuid,
}

/// One claim of the official wording's premise chain.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PremiseItem {
    pub(super) claim: Uuid,
    /// 0 for a premise, otherwise the `DependsOn` steps from the nearest one.
    pub(super) depth: usize,
    pub(super) state: EpistemicState,
    pub(super) body: ContentRef,
    pub(super) condition: Option<ContentRef>,
    /// The claim's recording and review count.
    pub(super) version: u64,
    /// The latest event that recorded or reviewed the claim.
    pub(super) event_id: Uuid,
    /// The latest event that set the condition text.
    pub(super) condition_event_id: Option<Uuid>,
    pub(super) evidence: Vec<EvidenceItem>,
}

impl PremiseItem {
    /// Shown in the conditions section: a conditional, if or uncertain
    /// state, or a stated condition.
    pub(super) fn is_condition(&self) -> bool {
        is_conditional(self.state) || self.condition.is_some()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum PointKind {
    /// An unresolved or under-review objection; the objector stays a lineage
    /// member and the reason is never read.
    Objection {
        objection: Uuid,
        objector: Uuid,
        status: ObjectionStatus,
    },
    /// A claim in a conditional, if or uncertain state.
    Conditional { state: EpistemicState },
    /// A `Disputes` relation to the claim `related`.
    Dispute {
        related: Uuid,
        related_body: ContentRef,
    },
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct PointItem {
    pub(super) kind: PointKind,
    pub(super) claim: Uuid,
    pub(super) body: ContentRef,
    /// The claim's version for a conditional claim.
    pub(super) version: Option<u64>,
    pub(super) event_id: Uuid,
}

/// Everything a draft is built from, with no body text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Collected {
    pub(super) official: OfficialInput,
    pub(super) premises: Vec<PremiseItem>,
    /// The premise chain stopped at its depth or size limit.
    pub(super) chain_truncated: bool,
    /// Evidence left out because the lineage limit was reached.
    pub(super) evidence_omitted: u64,
    pub(super) points: Vec<PointItem>,
    /// Open points beyond [`MAX_OPEN_POINTS`].
    pub(super) points_omitted: u64,
    /// Every common-visible material of the topic at the snapshot; used only
    /// to decide whether a stored lineage's evidence is still readable.
    pub(super) visible_materials: BTreeSet<Uuid>,
    /// The streams the draft used, with their versions at the snapshot.
    pub(super) streams: BTreeMap<Uuid, u64>,
}

pub(super) fn is_conditional(state: EpistemicState) -> bool {
    matches!(
        state,
        EpistemicState::ConditionalAssumption
            | EpistemicState::IfPremise
            | EpistemicState::Uncertainty
    )
}

impl Collected {
    /// Every content reference the renderer reads.
    pub(super) fn content_refs(&self) -> Vec<&ContentRef> {
        let mut refs = vec![&self.official.wording];
        refs.extend(self.official.conditions.iter());
        refs.extend(self.official.uncertainty.iter());
        for premise in &self.premises {
            refs.push(&premise.body);
            refs.extend(premise.condition.iter());
            refs.extend(premise.evidence.iter().map(|evidence| &evidence.title));
        }
        for point in &self.points {
            refs.push(&point.body);
            if let PointKind::Dispute { related_body, .. } = &point.kind {
                refs.push(related_body);
            }
        }
        refs
    }

    /// The lineage of the draft, ordered by section and then in template
    /// order. Each entry names an input the renderer reads.
    pub(super) fn lineage(&self) -> Vec<LineageEntry> {
        let official = &self.official;
        let entry = |section, source, event_id| LineageEntry {
            section,
            source,
            event_id,
            content: None,
            source_id: None,
            related_id: None,
            version: None,
            state: None,
            member: None,
            statement: None,
        };
        let mut lineage = Vec::new();
        lineage.push(LineageEntry {
            content: Some(official.wording.clone()),
            version: Some(official.wording_version),
            ..entry(
                DraftSection::OfficialDecision,
                LineageSource::OfficialWording,
                official.event_id,
            )
        });
        lineage.push(LineageEntry {
            member: Some(official.officialized_by),
            version: Some(official.official_version),
            ..entry(
                DraftSection::OfficialDecision,
                LineageSource::OfficializedBy,
                official.event_id,
            )
        });
        for (member, statement) in &official.agreements {
            lineage.push(LineageEntry {
                member: Some(*member),
                statement: Some(*statement),
                version: Some(official.wording_version),
                ..entry(
                    DraftSection::OfficialDecision,
                    LineageSource::OfficialAgreement,
                    official.event_id,
                )
            });
        }
        for (reference, source) in [
            (&official.conditions, LineageSource::OfficialConditions),
            (&official.uncertainty, LineageSource::OfficialUncertainty),
        ] {
            lineage.push(LineageEntry {
                content: reference.clone(),
                version: reference.as_ref().map(|_| official.official_version),
                state: reference.is_none().then_some(LineageState::Unconfirmed),
                ..entry(
                    DraftSection::ConditionsAndUncertainty,
                    source,
                    official.event_id,
                )
            });
        }
        for premise in self
            .premises
            .iter()
            .filter(|premise| premise.is_condition())
        {
            lineage.push(LineageEntry {
                content: premise.condition.clone(),
                source_id: Some(premise.claim),
                version: Some(premise.version),
                state: Some(LineageState::Epistemic(premise.state)),
                ..entry(
                    DraftSection::ConditionsAndUncertainty,
                    LineageSource::ClaimCondition,
                    premise.condition_event_id.unwrap_or(premise.event_id),
                )
            });
        }
        for premise in &self.premises {
            lineage.push(LineageEntry {
                content: Some(premise.body.clone()),
                source_id: Some(premise.claim),
                version: Some(premise.version),
                state: Some(LineageState::Premise {
                    state: premise.state,
                    depth: premise.depth as u64,
                }),
                ..entry(
                    DraftSection::PremisesAndEvidence,
                    LineageSource::PremiseClaim,
                    premise.event_id,
                )
            });
            for evidence in &premise.evidence {
                lineage.push(LineageEntry {
                    content: Some(evidence.title.clone()),
                    source_id: Some(evidence.material),
                    related_id: Some(premise.claim),
                    version: Some(evidence.version),
                    ..entry(
                        DraftSection::PremisesAndEvidence,
                        LineageSource::Evidence,
                        evidence.event_id,
                    )
                });
            }
        }
        for (kind, count) in [
            (OmissionKind::PremiseChain, 0, self.chain_truncated),
            (
                OmissionKind::Evidence,
                self.evidence_omitted,
                self.evidence_omitted > 0,
            ),
        ]
        .into_iter()
        .filter_map(|(kind, count, shown)| shown.then_some((kind, count)))
        {
            lineage.push(LineageEntry {
                state: Some(LineageState::Omitted { kind, count }),
                ..entry(
                    DraftSection::PremisesAndEvidence,
                    LineageSource::Omission,
                    official.event_id,
                )
            });
        }
        for point in &self.points {
            lineage.push(match &point.kind {
                PointKind::Objection {
                    objection,
                    objector,
                    status,
                } => LineageEntry {
                    content: Some(point.body.clone()),
                    source_id: Some(*objection),
                    related_id: Some(point.claim),
                    member: Some(*objector),
                    state: Some(LineageState::Objection(*status)),
                    ..entry(
                        DraftSection::OpenDissent,
                        LineageSource::Objection,
                        point.event_id,
                    )
                },
                PointKind::Conditional { state } => LineageEntry {
                    content: Some(point.body.clone()),
                    source_id: Some(point.claim),
                    version: point.version,
                    state: Some(LineageState::Epistemic(*state)),
                    ..entry(
                        DraftSection::OpenDissent,
                        LineageSource::ConditionalClaim,
                        point.event_id,
                    )
                },
                PointKind::Dispute { related, .. } => LineageEntry {
                    content: Some(point.body.clone()),
                    source_id: Some(point.claim),
                    related_id: Some(*related),
                    state: Some(LineageState::Unresolved),
                    ..entry(
                        DraftSection::OpenDissent,
                        LineageSource::Dispute,
                        point.event_id,
                    )
                },
            });
        }
        if self.points_omitted > 0 {
            lineage.push(LineageEntry {
                state: Some(LineageState::Omitted {
                    kind: OmissionKind::OpenPoints,
                    count: self.points_omitted,
                }),
                ..entry(
                    DraftSection::OpenDissent,
                    LineageSource::Omission,
                    official.event_id,
                )
            });
        }
        lineage
    }
}

/// Header event ids of the latest event that set each input.
#[derive(Default)]
struct Latest {
    claim: BTreeMap<Uuid, Uuid>,
    condition: BTreeMap<Uuid, Uuid>,
    material: BTreeMap<Uuid, Uuid>,
    disputes: Vec<(Uuid, Uuid, Uuid)>,
}

fn latest_events(snapshot: &WorkbenchSnapshot) -> Latest {
    let topic = snapshot.access.facts.topic_id;
    let mut latest = Latest::default();
    for recorded in &snapshot.events {
        let event_id = recorded.header.event_id;
        match &recorded.event {
            DomainEvent::ClaimRecorded(event) if event.topic_id == topic => {
                latest.claim.insert(event.claim_id, event_id);
                if event.condition.is_some() {
                    latest.condition.insert(event.claim_id, event_id);
                }
            }
            DomainEvent::ClaimReviewed(event) if event.topic_id == topic => {
                latest.claim.insert(event.claim_id, event_id);
                if event.condition.is_some() {
                    latest.condition.insert(event.claim_id, event_id);
                }
            }
            DomainEvent::MaterialRegistered(event) if event.topic_id == topic => {
                latest.material.insert(event.material_id, event_id);
            }
            DomainEvent::MaterialRevised(event) if event.topic_id == topic => {
                latest.material.insert(event.material_id, event_id);
            }
            DomainEvent::ClaimRelated(event)
                if event.topic_id == topic && event.kind == RelationKind::Disputes =>
            {
                latest
                    .disputes
                    .push((event.claim_id, event.related_claim_id, event_id));
            }
            _ => {}
        }
    }
    latest
}

/// The common-visible inputs of the draft of `current`, judged on `snapshot`
/// for the current member `viewer`. A `TopicMembers` material that is neither
/// withdrawn, access-lost nor an unconfirmed extraction and that `viewer` may
/// see is evidence; nothing else about materials is read.
pub(super) fn collect(
    snapshot: &WorkbenchSnapshot,
    viewer: Uuid,
    current: &CurrentOfficial,
) -> Result<Collected, WorkbenchError> {
    let fold = Fold::from_snapshot(snapshot);
    let graph = premise_graph(snapshot);
    let latest = latest_events(snapshot);
    let record = &current.record;
    let official = OfficialInput {
        event_id: current.event_id,
        official_version: record.official_version,
        wording_version: record.wording_version,
        topic_version: record.topic_version,
        wording: record.wording.clone(),
        conditions: record.conditions.clone(),
        uncertainty: record.uncertainty.clone(),
        agreements: record
            .agreements
            .iter()
            .map(|agreement| (agreement.member, agreement.statement_id))
            .collect(),
        officialized_by: record.officialized_by,
    };
    let visible_materials: BTreeSet<Uuid> = fold
        .materials
        .iter()
        .filter(|(_, material)| {
            material.registration.audience == MaterialAudience::TopicMembers
                && !material.excluded()
                && AccessService::<dyn AccessReadPort>::material_visible(
                    viewer,
                    snapshot,
                    &material.registration,
                )
        })
        .map(|(id, _)| *id)
        .collect();
    let mut streams = BTreeMap::new();
    let mut use_stream = |id: Uuid| {
        streams.insert(id, fold.versions.get(&id).copied().unwrap_or_default());
    };
    use_stream(decision_stream_id(snapshot.access.facts.topic_id));

    let chain = graph.chain(graph.premises(record.wording_version));
    let mut premises = Vec::with_capacity(chain.claims.len());
    for chained in &chain.claims {
        let claim = graph
            .claim(chained.claim_id)
            .ok_or(WorkbenchError::Unavailable)?;
        let version = fold
            .claims
            .get(&claim.claim_id)
            .map(|refs| refs.version)
            .ok_or(WorkbenchError::Unavailable)?;
        let event_id = *latest
            .claim
            .get(&claim.claim_id)
            .ok_or(WorkbenchError::Unavailable)?;
        let evidence = claim
            .citations
            .iter()
            .filter(|citation| visible_materials.contains(&citation.material_id))
            .filter_map(|citation| {
                let material = fold.materials.get(&citation.material_id)?;
                Some(EvidenceItem {
                    material: citation.material_id,
                    version: citation.version,
                    title: material.registration.title.clone(),
                    event_id: *latest.material.get(&citation.material_id)?,
                })
            })
            .collect();
        use_stream(claim.claim_id);
        premises.push(PremiseItem {
            claim: claim.claim_id,
            depth: chained.depth,
            state: claim.state,
            body: claim.body.clone(),
            condition: claim.condition.clone(),
            version,
            event_id,
            condition_event_id: latest.condition.get(&claim.claim_id).copied(),
            evidence,
        });
    }

    // The same points as the official view: every claim's unresolved or
    // under-review objections and conditional states, then the disputes.
    let mut objections: BTreeMap<Uuid, Vec<_>> = BTreeMap::new();
    for model in objection_models(snapshot, &BTreeSet::new()) {
        if matches!(
            model.status,
            ObjectionStatus::Reviewing | ObjectionStatus::Unresolved
        ) {
            objections.entry(model.claim_id).or_default().push(model);
        }
    }
    for list in objections.values_mut() {
        list.sort_by_key(|model| (model.raised_at_micros, model.objection_id));
    }
    let mut all_points = Vec::new();
    for claim in graph.claims() {
        let version = fold.claims.get(&claim.claim_id).map(|refs| refs.version);
        let claim_event = latest.claim.get(&claim.claim_id).copied();
        for model in objections.remove(&claim.claim_id).unwrap_or_default() {
            all_points.push((
                PointItem {
                    kind: PointKind::Objection {
                        objection: model.objection_id,
                        objector: model.raised_by,
                        status: model.status,
                    },
                    claim: claim.claim_id,
                    body: claim.body.clone(),
                    version: None,
                    event_id: model
                        .resolutions
                        .last()
                        .map_or(model.raised_event_id, |resolution| resolution.event_id),
                },
                vec![model.objection_id, claim.claim_id],
            ));
        }
        if is_conditional(claim.state) {
            all_points.push((
                PointItem {
                    kind: PointKind::Conditional { state: claim.state },
                    claim: claim.claim_id,
                    body: claim.body.clone(),
                    version,
                    event_id: claim_event.ok_or(WorkbenchError::Unavailable)?,
                },
                vec![claim.claim_id],
            ));
        }
    }
    for (claim_id, related_id, event_id) in &latest.disputes {
        let (Some(claim), Some(related)) = (graph.claim(*claim_id), graph.claim(*related_id))
        else {
            continue;
        };
        all_points.push((
            PointItem {
                kind: PointKind::Dispute {
                    related: related.claim_id,
                    related_body: related.body.clone(),
                },
                claim: claim.claim_id,
                body: claim.body.clone(),
                version: None,
                event_id: *event_id,
            },
            vec![claim.claim_id, related.claim_id],
        ));
    }
    let points_omitted = all_points.len().saturating_sub(MAX_OPEN_POINTS) as u64;
    all_points.truncate(MAX_OPEN_POINTS);
    let mut points = Vec::with_capacity(all_points.len());
    for (point, used) in all_points {
        for id in used {
            use_stream(id);
        }
        points.push(point);
    }

    // The draft's lineage stays within the domain limit: evidence is the one
    // input without a fixed bound, so it yields to the rest.
    let mut collected = Collected {
        official,
        premises,
        chain_truncated: chain.truncated,
        evidence_omitted: 0,
        points,
        points_omitted,
        visible_materials,
        streams: BTreeMap::new(),
    };
    let evidence_total: usize = collected
        .premises
        .iter()
        .map(|premise| premise.evidence.len())
        .sum();
    let mut budget = crate::MAX_LINEAGE_ENTRIES
        .saturating_sub(collected.lineage().len().saturating_sub(evidence_total))
        // The chain omission the evidence cut itself records.
        .saturating_sub(1);
    if evidence_total > budget {
        for premise in &mut collected.premises {
            let keep = premise.evidence.len().min(budget);
            budget -= keep;
            collected.evidence_omitted += (premise.evidence.len() - keep) as u64;
            premise.evidence.truncate(keep);
        }
    }
    for premise in &collected.premises {
        for evidence in &premise.evidence {
            use_stream(evidence.material);
        }
    }
    collected.streams = streams;
    Ok(collected)
}
