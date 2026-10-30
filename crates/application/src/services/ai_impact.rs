// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read-time, viewer-authorized impact of existing evidence facts on AI outputs.

use std::collections::{BTreeMap, BTreeSet};

use crate::{AiSessionView, ChangeTarget, DomainEvent, MaterialCitation, Uuid, WorkbenchSnapshot};
use ideapot_wire::AiStaleReasonWire;

#[derive(Default)]
struct Dependencies {
    materials: Vec<MaterialCitation>,
    claims: BTreeSet<Uuid>,
    outputs: BTreeSet<Uuid>,
}

/// Contains no protected source identifiers in its presentation status. Construct
/// it again at each read/use boundary; it is not a persisted freshness decision.
#[derive(Default)]
pub struct AiImpact {
    stale: BTreeMap<Uuid, Vec<AiStaleReasonWire>>,
    dependencies: BTreeMap<Uuid, Dependencies>,
    visible_materials: BTreeSet<Uuid>,
}

impl AiImpact {
    pub fn evaluate(viewer: Uuid, snapshot: &WorkbenchSnapshot, session: &AiSessionView) -> Self {
        if snapshot.access.facts.topic_id != session.state.topic_id {
            return Self::default();
        }
        let fold = super::workbench::Fold::from_snapshot(snapshot);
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
        let mut result = Self {
            visible_materials,
            ..Self::default()
        };
        let nodes = session
            .turns
            .iter()
            .map(|turn| (&turn.answer_ref, turn.provenance.as_ref(), &[][..], &[][..]))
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
            for record in &snapshot.events {
                if !provenance.used_event_ids.contains(&record.header.event_id) {
                    continue;
                }
                match &record.event {
                    DomainEvent::ClaimRecorded(claim) => {
                        dependencies
                            .materials
                            .extend(claim.evidence.iter().cloned());
                        dependencies.claims.insert(claim.claim_id);
                    }
                    DomainEvent::ClaimReviewed(claim) => {
                        dependencies
                            .materials
                            .extend(claim.evidence.iter().cloned());
                        dependencies.claims.insert(claim.claim_id);
                    }
                    _ => {}
                }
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
            let mut reasons = Vec::new();
            for citation in &dependencies.materials {
                if !result.visible_materials.contains(&citation.material_id) {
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

    pub fn is_stale(&self, output_id: Uuid) -> bool {
        self.stale
            .get(&output_id)
            .is_some_and(|reasons| !reasons.is_empty())
    }

    /// Reusable 3.11 entry point. Historical claim events, not today's claim
    /// fold, establish dependency. Transitive outputs are included as well.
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
                    ChangeTarget::Claim { id } => deps.claims.contains(id),
                    // Invariant impact belongs to story 3.13.
                    ChangeTarget::Invariant { .. } => false,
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
