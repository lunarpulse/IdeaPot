// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read-time, viewer-authorized impact of existing evidence facts on AI outputs.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    AiSessionView, ChangeCause, ChangeCauseKind, ChangeTarget, DomainEvent, MaterialCitation,
    RecordedDomainEvent, Uuid, WorkbenchSnapshot,
};
use ideapot_wire::AiStaleReasonWire;

#[derive(Default)]
struct Dependencies {
    materials: Vec<MaterialCitation>,
    corrected_claims: BTreeSet<Uuid>,
    revised_invariants: BTreeSet<Uuid>,
    outputs: BTreeSet<Uuid>,
}

/// Contains no protected source identifiers in its presentation status. Construct
/// it again at each read/use boundary; it is not a persisted freshness decision.
#[derive(Default)]
pub struct AiImpact {
    stale: BTreeMap<Uuid, Vec<AiStaleReasonWire>>,
    dependencies: BTreeMap<Uuid, Dependencies>,
    visible_materials: BTreeSet<Uuid>,
    connector_derived: BTreeSet<Uuid>,
}

/// Claim records are topic-member visible even when some citations are hidden.
/// Validate the cause's source fact without reading or exposing citation content.
pub(crate) fn authorized_claim_correction<'a>(
    viewer: Uuid,
    snapshot: &'a WorkbenchSnapshot,
    cause: &ChangeCause,
) -> Option<(usize, &'a RecordedDomainEvent)> {
    if !snapshot.access.facts.members.contains(&viewer)
        || cause.kind != ChangeCauseKind::ClaimCorrected
    {
        return None;
    }
    let ChangeTarget::Claim { id } = cause.target else {
        return None;
    };
    snapshot.events.iter().enumerate().find(|(_, record)| {
        record.header.event_id == cause.event_id
            && record.header.stream_id == id
            && matches!(
                &record.event,
                DomainEvent::ClaimReviewed(review)
                    if review.claim_id == id
                        && review.topic_id == snapshot.access.facts.topic_id
            )
    })
}

/// Invariant revisions are member-visible topic-stream facts, including when no
/// alignment existed to produce an invalidation reaction.
pub(crate) fn authorized_invariant_revision<'a>(
    viewer: Uuid,
    snapshot: &'a WorkbenchSnapshot,
    cause: &ChangeCause,
) -> Option<(usize, &'a RecordedDomainEvent)> {
    if !snapshot.access.facts.members.contains(&viewer)
        || cause.kind != ChangeCauseKind::InvariantRevised
    {
        return None;
    }
    let ChangeTarget::Invariant { id } = cause.target else {
        return None;
    };
    snapshot.events.iter().enumerate().find(|(_, record)| {
        record.header.event_id == cause.event_id
            && record.header.stream_id == snapshot.access.facts.topic_id
            && matches!(
                &record.event,
                DomainEvent::TopicInvariantRevised(revision)
                    if revision.invariant_id == id
                        && revision.topic_id == snapshot.access.facts.topic_id
            )
    })
}

impl AiImpact {
    pub fn evaluate(viewer: Uuid, snapshot: &WorkbenchSnapshot, session: &AiSessionView) -> Self {
        if snapshot.access.facts.topic_id != session.state.topic_id {
            return Self::default();
        }
        let fold = super::workbench::Fold::from_snapshot(snapshot);
        let lineage = super::connector_lineage::ConnectorLineage::of(snapshot, &fold);
        let shares =
            super::access::AccessService::<dyn crate::AccessReadPort>::sharing_states(snapshot);
        let visible_materials: BTreeSet<_> = fold
            .materials
            .iter()
            .filter_map(|(id, material)| {
                ideapot_domain::access::material_visible(
                    viewer,
                    &snapshot.access.facts,
                    &material.registration,
                    &shares,
                )
                .then_some(*id)
            })
            .collect();
        // Materials once shared with the viewer whose share has stopped and
        // that the viewer cannot read now: an automatic question that rested
        // on one keeps no readable text (hidden as unavailable), while the
        // ordinary outputs keep their existing visibility contract.
        let lost_materials: BTreeSet<Uuid> = shares
            .iter()
            .filter(|state| state.stopped)
            .filter_map(|state| state.share.as_ref())
            .filter(|share| share.recipients.contains(&viewer))
            .filter_map(|share| match &share.item {
                ideapot_domain::sharing::SharedItem::Material { material_id } => Some(*material_id),
                _ => None,
            })
            .filter(|id| !visible_materials.contains(id))
            .collect();
        let mut result = Self {
            visible_materials,
            ..Self::default()
        };
        let mut corrections: BTreeMap<Uuid, BTreeMap<Uuid, usize>> = BTreeMap::new();
        let mut revisions: BTreeMap<Uuid, BTreeMap<Uuid, usize>> = BTreeMap::new();
        for (index, record) in snapshot.events.iter().enumerate() {
            if let DomainEvent::TopicInvariantRevised(revision) = &record.event {
                if snapshot.access.facts.members.contains(&viewer)
                    && record.header.stream_id == snapshot.access.facts.topic_id
                    && revision.topic_id == snapshot.access.facts.topic_id
                {
                    revisions
                        .entry(revision.invariant_id)
                        .or_default()
                        .insert(record.header.event_id, index);
                }
            }
            let cause = match &record.event {
                DomainEvent::TopicContextAdvanced(event)
                    if event.topic_id == snapshot.access.facts.topic_id
                        && event.material_id.is_none()
                        && event.material_version.is_none() =>
                {
                    event.cause.as_ref()
                }
                DomainEvent::AlignmentInvalidated(event)
                    if event.topic_id == snapshot.access.facts.topic_id
                        && event.material_id.is_none()
                        && event.material_version.is_none() =>
                {
                    event.cause.as_ref()
                }
                _ => None,
            };
            let Some(cause) = cause else {
                continue;
            };
            let Some((index, correction)) = authorized_claim_correction(viewer, snapshot, cause)
            else {
                continue;
            };
            corrections
                .entry(correction.header.stream_id)
                .or_default()
                .insert(correction.header.event_id, index);
        }
        // A claim draft depends on every material pin the provider received,
        // read from its stored request: cited or not. An unreadable request
        // has unknown dependencies, like a legacy output.
        let draft_materials: Vec<Vec<MaterialCitation>> = session
            .claim_drafts
            .iter()
            .map(|draft| {
                serde_json::from_str::<super::claim_drafts::ClaimDraftRequest>(&draft.question)
                    .map(|request| request.materials)
                    .unwrap_or_default()
            })
            .collect();
        let nodes =
            session
                .turns
                .iter()
                .map(|turn| (&turn.answer_ref, turn.provenance.as_ref(), &[][..], &[][..]))
                .chain(session.breadth_depth_checks.iter().map(|check| {
                    (
                        &check.answer_ref,
                        check.provenance.as_ref(),
                        &[][..],
                        &[][..],
                    )
                }))
                .chain(session.wording_clarifications.iter().map(|clarification| {
                    (
                        &clarification.answer_ref,
                        clarification.provenance.as_ref(),
                        &[][..],
                        &[][..],
                    )
                }))
                .chain(session.claim_drafts.iter().zip(&draft_materials).map(
                    |(draft, materials)| {
                        (
                            &draft.answer_ref,
                            draft.provenance.as_ref(),
                            materials.as_slice(),
                            &[][..],
                        )
                    },
                ))
                // A private automatic question and its reason depend on the
                // records its prompt carried, like any other output. They are
                // never a turn, so no other output depends on them.
                .chain(session.automatic_question_outputs.iter().map(|output| {
                    (
                        &output.answer_ref,
                        output.provenance.as_ref(),
                        &[][..],
                        &[][..],
                    )
                }))
                // Review and context-check outputs are dependency nodes too.
                .chain(session.automatic_step_outputs.iter().map(|output| {
                    (
                        &output.answer_ref,
                        output.provenance.as_ref(),
                        &[][..],
                        &[][..],
                    )
                }))
                .chain(session.summaries.iter().map(|summary| {
                    (
                        &summary.output,
                        summary.provenance.as_ref(),
                        summary.materials.as_slice(),
                        summary.turns.as_slice(),
                    )
                }));
        for (output, provenance, materials, turns) in nodes {
            // Legacy outputs have unknown dependencies, not an invented stale state.
            let Some(provenance) = provenance else {
                continue;
            };
            let mut dependencies = Dependencies {
                materials: materials.to_vec(),
                ..Dependencies::default()
            };
            let mut derived = false;
            for (index, record) in snapshot.events.iter().enumerate() {
                if !provenance.used_event_ids.contains(&record.header.event_id) {
                    continue;
                }
                derived |= lineage.derives(&record.event);
                let claim = match &record.event {
                    DomainEvent::ClaimRecorded(claim)
                        if claim.topic_id == snapshot.access.facts.topic_id =>
                    {
                        Some((claim.claim_id, &claim.evidence))
                    }
                    DomainEvent::ClaimReviewed(claim)
                        if claim.topic_id == snapshot.access.facts.topic_id =>
                    {
                        Some((claim.claim_id, &claim.evidence))
                    }
                    _ => None,
                };
                if let Some((claim_id, evidence)) = claim {
                    dependencies.materials.extend(evidence.iter().cloned());
                    if corrections.get(&claim_id).is_some_and(|corrections| {
                        corrections.iter().any(|(event_id, correction_index)| {
                            index < *correction_index
                                && !provenance.used_event_ids.contains(event_id)
                        })
                    }) {
                        dependencies.corrected_claims.insert(claim_id);
                    }
                }
                let invariant_id = match &record.event {
                    DomainEvent::TopicInvariantProposed(invariant)
                        if invariant.topic_id == snapshot.access.facts.topic_id
                            && record.header.stream_id == invariant.topic_id =>
                    {
                        Some(invariant.invariant_id)
                    }
                    DomainEvent::TopicInvariantRevised(invariant)
                        if invariant.topic_id == snapshot.access.facts.topic_id
                            && record.header.stream_id == invariant.topic_id =>
                    {
                        Some(invariant.invariant_id)
                    }
                    _ => None,
                };
                if let Some(invariant_id) = invariant_id {
                    if revisions.get(&invariant_id).is_some_and(|revisions| {
                        revisions.iter().any(|(event_id, revision_index)| {
                            index < *revision_index && !provenance.used_event_ids.contains(event_id)
                        })
                    }) {
                        dependencies.revised_invariants.insert(invariant_id);
                    }
                }
            }
            derived |= lineage.cites(&dependencies.materials);
            if derived {
                result.connector_derived.insert(output.content_id);
            }
            for turn in &session.turns {
                if turn.answer_ref != *output
                    && (turns.contains(&turn.answer_ref)
                        || provenance.used_content.contains(&turn.answer_ref)
                        || provenance.used_content.contains(&turn.question_ref)
                        || provenance.used_event_ids.contains(&turn.event_id))
                {
                    dependencies.outputs.insert(turn.answer_ref.content_id);
                }
            }
            // A later automatic question rests on the earlier ones its prompt
            // carried; losing an earlier source reaches its descendants.
            for earlier in &session.automatic_question_outputs {
                if earlier.answer_ref != *output
                    && provenance.used_content.contains(&earlier.question_ref)
                {
                    dependencies.outputs.insert(earlier.answer_ref.content_id);
                }
            }
            // A review, a context check or a later question that carried a
            // step output's answer depends on that step output.
            if provenance.purpose.starts_with("automatic-") {
                for step in &session.automatic_step_outputs {
                    if step.answer_ref != *output
                        && provenance.used_content.contains(&step.answer_ref)
                    {
                        dependencies.outputs.insert(step.answer_ref.content_id);
                    }
                }
            }
            let mut reasons = Vec::new();
            if !dependencies.corrected_claims.is_empty() {
                reasons.push(AiStaleReasonWire::ClaimCorrected);
            }
            if !dependencies.revised_invariants.is_empty() {
                reasons.push(AiStaleReasonWire::InvariantRevised);
            }
            for citation in &dependencies.materials {
                if !result.visible_materials.contains(&citation.material_id) {
                    if provenance.purpose == ideapot_domain::ai_session::AUTOMATIC_QUESTION_PURPOSE
                        && lost_materials.contains(&citation.material_id)
                        && !reasons.contains(&AiStaleReasonWire::OriginalLocationUnavailable)
                    {
                        reasons.push(AiStaleReasonWire::OriginalLocationUnavailable);
                    }
                    continue;
                }
                for record in &snapshot.events {
                    if provenance.used_event_ids.contains(&record.header.event_id) {
                        continue;
                    }
                    let reason = match &record.event {
                        DomainEvent::MaterialRevised(event)
                            if event.material_id == citation.material_id
                                && event.version > citation.version =>
                        {
                            Some(AiStaleReasonWire::EvidenceRevised)
                        }
                        DomainEvent::MaterialWithdrawn(event)
                            if event.material_id == citation.material_id =>
                        {
                            Some(AiStaleReasonWire::SourceWithdrawn)
                        }
                        DomainEvent::MaterialAccessLost(event)
                            if event.material_id == citation.material_id =>
                        {
                            Some(AiStaleReasonWire::OriginalLocationUnavailable)
                        }
                        _ => None,
                    };
                    if let Some(reason) = reason {
                        if !reasons.contains(&reason) {
                            reasons.push(reason);
                        }
                    }
                }
            }
            result.stale.insert(output.content_id, reasons);
            result.dependencies.insert(output.content_id, dependencies);
        }
        // A later output that carried an earlier derived one is derived too.
        loop {
            let affected: Vec<_> = result
                .dependencies
                .iter()
                .filter(|(id, deps)| {
                    !result.connector_derived.contains(id)
                        && deps
                            .outputs
                            .iter()
                            .any(|source| result.connector_derived.contains(source))
                })
                .map(|(id, _)| *id)
                .collect();
            if affected.is_empty() {
                break;
            }
            result.connector_derived.extend(affected);
        }
        // Fixed point also handles a summary whose source answer was itself
        // produced using an earlier answer. Missing legacy lineage is a leaf.
        loop {
            let affected: Vec<_> = result
                .dependencies
                .iter()
                .filter_map(|(id, deps)| {
                    let depends_on_stale =
                        deps.outputs.iter().any(|source| result.is_stale(*source));
                    (depends_on_stale
                        && !result.stale[id].contains(&AiStaleReasonWire::DependsOnStaleAnswer))
                    .then_some(*id)
                })
                .collect();
            if affected.is_empty() {
                break;
            }
            for id in affected {
                result
                    .stale
                    .entry(id)
                    .or_default()
                    .push(AiStaleReasonWire::DependsOnStaleAnswer);
            }
        }
        result
    }

    pub fn stale(&self, output_id: Uuid) -> Vec<AiStaleReasonWire> {
        self.stale.get(&output_id).cloned().unwrap_or_default()
    }

    /// Whether the output's recorded inputs include a connector material or a
    /// record that rests on one (directly, or through an earlier output that
    /// did). Such an output is history the AI is never given again.
    pub fn is_connector_derived(&self, output_id: Uuid) -> bool {
        self.connector_derived.contains(&output_id)
    }

    pub fn is_stale(&self, output_id: Uuid) -> bool {
        self.stale
            .get(&output_id)
            .is_some_and(|reasons| !reasons.is_empty())
    }

    /// Historical source events establish dependency, but only later authorized
    /// changes missing from lineage impact claim or invariant derivatives.
    pub fn impacted_derivatives(&self, target: &ChangeTarget) -> BTreeSet<Uuid> {
        let mut affected: BTreeSet<_> = self
            .dependencies
            .iter()
            .filter_map(|(id, deps)| {
                let direct = match target {
                    ChangeTarget::Material { id } => {
                        self.visible_materials.contains(id)
                            && deps
                                .materials
                                .iter()
                                .any(|citation| citation.material_id == *id)
                    }
                    ChangeTarget::Claim { id } => deps.corrected_claims.contains(id),
                    ChangeTarget::Invariant { id } => deps.revised_invariants.contains(id),
                    // AI derivatives never depend on a decision or scope objection (AD-5),
                    // nor on a client statement or a client review response, which stay
                    // out of AI context (D2); nor does a concept meaning, which
                    // is never an AI input.
                    ChangeTarget::Decision { .. }
                    | ChangeTarget::ScopeObjection { .. }
                    | ChangeTarget::ClientStatement { .. }
                    | ChangeTarget::ClientReview { .. }
                    | ChangeTarget::ConceptMeaning { .. } => false,
                };
                direct.then_some(*id)
            })
            .collect();
        loop {
            let indirect: Vec<_> = self
                .dependencies
                .iter()
                .filter_map(|(id, deps)| {
                    (!affected.contains(id)
                        && deps.outputs.iter().any(|source| affected.contains(source)))
                    .then_some(*id)
                })
                .collect();
            if indirect.is_empty() {
                break;
            }
            affected.extend(indirect);
        }
        affected
    }

    /// Material streams needed by a use operation, including historical claims
    /// no longer present in the current claim fold. Hidden causes stay absent.
    pub fn material_dependencies(&self) -> Vec<Uuid> {
        self.dependencies
            .values()
            .flat_map(|deps| &deps.materials)
            .map(|citation| citation.material_id)
            .filter(|id| self.visible_materials.contains(id))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect()
    }

    pub fn material_dependencies_for(&self, outputs: &[Uuid]) -> Vec<Uuid> {
        self.potential_material_dependencies_for(outputs)
            .into_iter()
            .filter(|id| self.visible_materials.contains(id))
            .collect()
    }

    /// Internal grant guard inputs, not viewer-visible status or version
    /// commitments. Knowing a dependency exists must not expose its hidden
    /// revisions; only a later grant to this viewer may trip this guard.
    pub(crate) fn potential_material_dependencies_for(&self, outputs: &[Uuid]) -> BTreeSet<Uuid> {
        let mut pending = outputs.to_vec();
        let mut visited = BTreeSet::new();
        let mut materials = BTreeSet::new();
        while let Some(output) = pending.pop() {
            if !visited.insert(output) {
                continue;
            }
            let Some(dependencies) = self.dependencies.get(&output) else {
                continue;
            };
            materials.extend(
                dependencies
                    .materials
                    .iter()
                    .map(|citation| citation.material_id),
            );
            pending.extend(&dependencies.outputs);
        }
        materials
    }
}

/// Convenience entry point for callers that already hold authorized session
/// metadata and a topic snapshot. No content bodies are read by this evaluator.
pub fn impacted_derivatives(
    viewer: Uuid,
    target: &ChangeTarget,
    snapshot: &WorkbenchSnapshot,
    session: &AiSessionView,
) -> BTreeSet<Uuid> {
    AiImpact::evaluate(viewer, snapshot, session).impacted_derivatives(target)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_client_statement_never_makes_an_ai_derivative_stale() {
        let id = Uuid::from_u128;
        let impact = AiImpact {
            dependencies: BTreeMap::from([
                (
                    id(10),
                    Dependencies {
                        corrected_claims: BTreeSet::from([id(3)]),
                        ..Dependencies::default()
                    },
                ),
                (
                    id(11),
                    Dependencies {
                        outputs: BTreeSet::from([id(10)]),
                        ..Dependencies::default()
                    },
                ),
            ]),
            ..AiImpact::default()
        };
        assert_eq!(
            impact.impacted_derivatives(&ChangeTarget::Claim { id: id(3) }),
            BTreeSet::from([id(10), id(11)])
        );
        assert!(impact
            .impacted_derivatives(&ChangeTarget::ClientStatement { id: id(3) })
            .is_empty());
        assert!(impact
            .impacted_derivatives(&ChangeTarget::ClientReview { id: id(3) })
            .is_empty());
        assert!(impact
            .impacted_derivatives(&ChangeTarget::ConceptMeaning {
                concept: 1,
                meaning: 1
            })
            .is_empty());
    }
}
