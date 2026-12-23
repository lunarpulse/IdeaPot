// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read-time, viewer-authorized impact of existing evidence facts on AI outputs.

use std::collections::{BTreeMap, BTreeSet};

use crate::{
    AiSessionView, ChangeCause, ChangeCauseKind, ChangeTarget, DomainEvent, MaterialCitation,
    RecordedDomainEvent, Uuid, WorkbenchSnapshot,
};
use ideapot_wire::AiStaleReasonWire;

use crate::{PortError, SharingAdministrators, WorkbenchReadPort};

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
    /// Outputs that carry the text of an original whose deletion was
    /// requested, or rest on one that does, with the originals they trace to.
    /// Independent of who reads.
    deletion_derived: BTreeMap<Uuid, BTreeSet<Uuid>>,
    /// Outputs with no recorded provenance that no recorded input of theirs
    /// ties to a requested original: neither a copy nor known to be free of one.
    untraced: BTreeSet<Uuid>,
    /// The reader the evaluation was made for.
    viewer: Uuid,
    /// The requested originals the reader may ask about: a topic member who
    /// sees the original and registered it, plus (after
    /// `with_sharing_administrators`) the visible ones a persisted
    /// administrator may ask about.
    told: BTreeSet<Uuid>,
    /// The requested originals the reader sees but did not register: told
    /// only when the persisted policy names the reader an administrator.
    admin_candidates: BTreeSet<Uuid>,
}

/// One original whose deletion was requested, with what an output must name
/// to have been made from it: the content of every version of it (title,
/// text, location, participation context) and the events of its stream.
/// A claim that merely cites the material names neither.
struct DeletedOriginal {
    content_ids: BTreeSet<Uuid>,
    event_ids: BTreeSet<Uuid>,
}

/// Every requested original of the snapshot's topic, keyed by material, or
/// with `all_originals` every material of it. The request itself
/// (`MaterialRefs::deletion`) decides, whoever reads.
fn deleted_originals(
    snapshot: &WorkbenchSnapshot,
    fold: &super::workbench::Fold,
    all_originals: bool,
) -> BTreeMap<Uuid, DeletedOriginal> {
    let mut originals = BTreeMap::new();
    for (material_id, refs) in &fold.materials {
        if !all_originals && refs.deletion.is_none() {
            continue;
        }
        let mut content_ids: BTreeSet<Uuid> = refs
            .history
            .iter()
            .flat_map(|version| {
                std::iter::once(version.body.content_id).chain(
                    version
                        .offline
                        .iter()
                        .map(|record| record.participation_context.content_id),
                )
            })
            .collect();
        let registration = &refs.registration;
        // An online version's marker and conversation range, and every
        // observation of the source (adopted or not) with its marker: each
        // is stored text of the original.
        content_ids.extend(
            refs.history
                .iter()
                .filter_map(|version| version.connector.as_ref())
                .flat_map(super::workbench::connector_marks)
                .map(|reference| reference.content_id),
        );
        for observation in &refs.observations {
            content_ids.insert(observation.body.content_id);
            content_ids.extend(
                super::workbench::connector_marks(&observation.connector)
                    .map(|reference| reference.content_id),
            );
        }
        content_ids.insert(registration.title.content_id);
        content_ids.insert(registration.body.content_id);
        content_ids.extend(
            registration
                .original_location
                .iter()
                .chain(registration.source_revision.iter())
                .map(|reference| reference.content_id),
        );
        content_ids.extend(
            registration
                .offline
                .iter()
                .map(|record| record.participation_context.content_id),
        );
        let event_ids = snapshot
            .events
            .iter()
            .filter(|record| record.header.stream_id == *material_id)
            .map(|record| record.header.event_id)
            .collect();
        originals.insert(
            *material_id,
            DeletedOriginal {
                content_ids,
                event_ids,
            },
        );
    }
    originals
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
        Self::evaluate_originals(viewer, snapshot, session, false)
    }

    /// The materials whose stored text or events the `outputs` (and the
    /// outputs they rest on) recorded as inputs, whether or not a deletion of
    /// them was requested and whoever may read them. Identifiers only: the
    /// caller fences these against a later deletion request, never shows them.
    pub fn provenance_roots(
        viewer: Uuid,
        snapshot: &WorkbenchSnapshot,
        session: &AiSessionView,
        outputs: &[Uuid],
    ) -> BTreeSet<Uuid> {
        let impact = Self::evaluate_originals(viewer, snapshot, session, true);
        outputs
            .iter()
            .filter_map(|output| impact.deletion_derived.get(output))
            .flatten()
            .copied()
            .collect()
    }

    /// The materials of the snapshot's topic whose stored text or events a
    /// call's own recorded input names (`used_content`, `used_event_ids`), by
    /// the rule `evaluate_originals` applies to a provenance. Identifiers
    /// only, whether or not a deletion was requested and whoever may read.
    pub fn input_roots(
        snapshot: &WorkbenchSnapshot,
        used_content: &[crate::ContentRef],
        used_event_ids: &[crate::EventId],
    ) -> BTreeSet<Uuid> {
        let fold = super::workbench::Fold::from_snapshot(snapshot);
        deleted_originals(snapshot, &fold, true)
            .into_iter()
            .filter(|(_, original)| {
                used_content
                    .iter()
                    .any(|used| original.content_ids.contains(&used.content_id))
                    || used_event_ids
                        .iter()
                        .any(|event_id| original.event_ids.contains(event_id))
            })
            .map(|(material_id, _)| material_id)
            .collect()
    }

    /// Whether a deletion of any of `roots` was requested in `snapshot`.
    pub fn any_requested(snapshot: &WorkbenchSnapshot, roots: &BTreeSet<Uuid>) -> bool {
        !roots.is_empty()
            && snapshot.events.iter().any(|record| {
                matches!(
                    &record.event,
                    DomainEvent::MaterialDeletionRequested(requested)
                        if roots.contains(&requested.material_id)
                )
            })
    }

    fn evaluate_originals(
        viewer: Uuid,
        snapshot: &WorkbenchSnapshot,
        session: &AiSessionView,
        all_originals: bool,
    ) -> Self {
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
        let deleted = deleted_originals(snapshot, &fold, all_originals);
        let member = super::access::AccessService::<dyn crate::AccessReadPort>::topic_decision(
            viewer,
            &snapshot.access,
        )
        .allowed;
        let mut told = BTreeSet::new();
        let mut admin_candidates = BTreeSet::new();
        if member {
            for material_id in deleted.keys() {
                if !visible_materials.contains(material_id) {
                    continue;
                }
                let registered_by = fold
                    .materials
                    .get(material_id)
                    .map(|material| material.registration.registered_by);
                if registered_by == Some(viewer) {
                    told.insert(*material_id);
                } else {
                    admin_candidates.insert(*material_id);
                }
            }
        }
        let mut result = Self {
            visible_materials,
            viewer,
            told,
            admin_candidates,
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
        let mut legacy_selected: BTreeMap<Uuid, BTreeSet<Uuid>> = BTreeMap::new();
        for (output, provenance, materials, turns) in nodes {
            // The requested originals whose text was pinned for this output.
            let mut roots: BTreeSet<Uuid> = materials
                .iter()
                .map(|citation| citation.material_id)
                .filter(|id| deleted.contains_key(id))
                .collect();
            // Legacy outputs have unknown dependencies, not an invented stale state.
            // What their own record names still counts for a requested original:
            // the materials a summary was composed from and the answers it selected.
            let Some(provenance) = provenance else {
                if roots.is_empty() {
                    result.untraced.insert(output.content_id);
                } else {
                    result.deletion_derived.insert(output.content_id, roots);
                }
                let selected: BTreeSet<Uuid> = session
                    .turns
                    .iter()
                    .filter(|turn| turn.answer_ref != *output && turns.contains(&turn.answer_ref))
                    .map(|turn| turn.answer_ref.content_id)
                    .collect();
                if !selected.is_empty() {
                    legacy_selected.insert(output.content_id, selected);
                }
                continue;
            };
            let mut dependencies = Dependencies {
                materials: materials.to_vec(),
                ..Dependencies::default()
            };
            // The text of a requested original reached this output when it
            // was selected or pinned for it, when one of its contents was
            // recorded as used, or when one of its stream's events was. A
            // claim that cites the material reaches none of these.
            for (material_id, original) in &deleted {
                if provenance
                    .used_content
                    .iter()
                    .any(|used| original.content_ids.contains(&used.content_id))
                    || provenance
                        .used_event_ids
                        .iter()
                        .any(|event_id| original.event_ids.contains(event_id))
                {
                    roots.insert(*material_id);
                }
            }
            if !roots.is_empty() {
                result.deletion_derived.insert(output.content_id, roots);
            }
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
            // An automatic question's prompt offers readable materials as
            // existing evidence, named or not: the question and its reason
            // depend on every material version whose body it carried, so a
            // later revision, withdrawal or stopped share reaches it like a
            // cited one.
            if provenance.purpose == ideapot_domain::ai_session::AUTOMATIC_QUESTION_PURPOSE {
                for (material_id, material) in &fold.materials {
                    for entry in &material.history {
                        if provenance.used_content.contains(&entry.body) {
                            dependencies.materials.push(MaterialCitation {
                                material_id: *material_id,
                                version: entry.version,
                            });
                        }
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
        // An output that carried a withheld one is withheld too.
        loop {
            let mut grown = Vec::new();
            for (id, sources) in result
                .dependencies
                .iter()
                .map(|(id, deps)| (id, &deps.outputs))
                .chain(legacy_selected.iter())
            {
                let inherited: BTreeSet<Uuid> = sources
                    .iter()
                    .filter_map(|source| result.deletion_derived.get(source))
                    .flatten()
                    .copied()
                    .collect();
                let known = result.deletion_derived.get(id);
                if !inherited.is_empty() && known.is_none_or(|known| !inherited.is_subset(known)) {
                    grown.push((*id, inherited));
                }
            }
            if grown.is_empty() {
                break;
            }
            for (id, roots) in grown {
                result.deletion_derived.entry(id).or_default().extend(roots);
            }
        }
        // A node known to rest on a requested original is no longer unknown.
        let known: Vec<Uuid> = result.deletion_derived.keys().copied().collect();
        for id in known {
            result.untraced.remove(&id);
            result
                .stale
                .entry(id)
                .or_default()
                .push(AiStaleReasonWire::SourceDeletionRequested);
        }
        // Fixed point also handles a summary whose source answer was itself
        // produced using an earlier answer. Missing legacy lineage is a leaf.
        loop {
            let affected: Vec<_> = result
                .dependencies
                .iter()
                .filter_map(|(id, deps)| {
                    if result.deletion_derived.contains_key(id) {
                        return None;
                    }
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

    /// Adds the originals a persisted administrator may ask about. Without
    /// the viewer among `administrators` nothing changes, so a reader whose
    /// list was not loaded is told only about what they registered.
    pub fn with_sharing_administrators(mut self, administrators: &SharingAdministrators) -> Self {
        if administrators.contains(self.viewer) {
            let candidates = std::mem::take(&mut self.admin_candidates);
            self.told.extend(candidates);
        }
        self
    }

    /// Evaluates for a reader whose presentation may tell the deletion
    /// reason. The administrator list is read from the store, and only when
    /// some output of the session traces to a visible requested original
    /// that was registered by someone else.
    pub async fn evaluate_for_reader(
        viewer: Uuid,
        snapshot: &WorkbenchSnapshot,
        session: &AiSessionView,
        reads: &dyn WorkbenchReadPort,
    ) -> Result<Self, PortError> {
        let impact = Self::evaluate(viewer, snapshot, session);
        if !impact
            .deletion_derived
            .values()
            .flatten()
            .any(|root| impact.admin_candidates.contains(root))
        {
            return Ok(impact);
        }
        let administrators = reads.sharing_policy_administrators().await?;
        Ok(impact.with_sharing_administrators(&administrators))
    }

    pub fn stale(&self, output_id: Uuid) -> Vec<AiStaleReasonWire> {
        self.stale.get(&output_id).cloned().unwrap_or_default()
    }

    /// The reasons a reader is shown. A withheld output made only from
    /// requested originals the reader may not ask about carries the reason of
    /// an output whose source is gone (`SourceWithdrawn`) instead of the
    /// deletion request, which is told only to those who may ask about it.
    /// Every other output shows exactly `stale`.
    pub fn shown_stale(&self, output_id: Uuid) -> Vec<AiStaleReasonWire> {
        let reasons = self.stale(output_id);
        let Some(roots) = self.deletion_derived.get(&output_id) else {
            return reasons;
        };
        if roots.iter().any(|root| self.told.contains(root)) {
            return reasons;
        }
        let mut shown = Vec::with_capacity(reasons.len());
        for reason in reasons {
            let reason = if reason == AiStaleReasonWire::SourceDeletionRequested {
                AiStaleReasonWire::SourceWithdrawn
            } else {
                reason
            };
            if !shown.contains(&reason) {
                shown.push(reason);
            }
        }
        shown
    }

    /// Whether the output's recorded inputs include a connector material or a
    /// record that rests on one (directly, or through an earlier output that
    /// did). Such an output is history the AI is never given again.
    pub fn is_connector_derived(&self, output_id: Uuid) -> bool {
        self.connector_derived.contains(&output_id)
    }

    /// Whether the output was made from an original whose deletion was
    /// requested, or from an output that was. Such an output's text is never
    /// shown, selected, shared or given to the AI again.
    pub fn withholds(&self, output_id: Uuid) -> bool {
        self.deletion_derived.contains_key(&output_id)
    }

    /// Presents a stored answer to a reader: the current reasons, and no text
    /// at all when the output is withheld.
    pub fn present(&self, output_id: Uuid, answer: &mut crate::ModelAnswer) {
        if self.withholds(output_id) {
            *answer = crate::ModelAnswer::withheld();
        }
        answer.stale = self.shown_stale(output_id);
    }

    /// Every withheld output of the evaluated session, with the requested
    /// originals each one traces to.
    pub fn withheld(&self) -> &BTreeMap<Uuid, BTreeSet<Uuid>> {
        &self.deletion_derived
    }

    /// Outputs whose dependencies were never recorded and that no recorded
    /// input ties to a requested original.
    pub(crate) fn untraced(&self) -> &BTreeSet<Uuid> {
        &self.untraced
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
    fn the_deletion_reason_is_shown_only_to_a_reader_who_may_ask_about_it() {
        let id = Uuid::from_u128;
        let (output, original, other) = (id(10), id(20), id(21));
        let build = |viewer: Uuid, told: &[Uuid], candidates: &[Uuid]| AiImpact {
            stale: BTreeMap::from([(
                output,
                vec![
                    AiStaleReasonWire::EvidenceRevised,
                    AiStaleReasonWire::SourceDeletionRequested,
                ],
            )]),
            deletion_derived: BTreeMap::from([(output, BTreeSet::from([original, other]))]),
            viewer,
            told: told.iter().copied().collect(),
            admin_candidates: candidates.iter().copied().collect(),
            ..AiImpact::default()
        };
        let neutral = vec![
            AiStaleReasonWire::EvidenceRevised,
            AiStaleReasonWire::SourceWithdrawn,
        ];
        let told_reasons = vec![
            AiStaleReasonWire::EvidenceRevised,
            AiStaleReasonWire::SourceDeletionRequested,
        ];
        // Nobody told: the neutral form, while the internal judgment is whole.
        let stranger = build(id(1), &[], &[original]);
        assert_eq!(stranger.shown_stale(output), neutral);
        assert_eq!(stranger.stale(output), told_reasons);
        assert!(stranger.withholds(output));
        // One of two originals told is enough.
        assert_eq!(
            build(id(1), &[other], &[]).shown_stale(output),
            told_reasons
        );
        // An administrator is told only for the originals they could see; with
        // no administrator named, a candidate stays untold (fail closed).
        let administrator = SharingAdministrators {
            accounts: BTreeSet::from([id(1)]),
            version: 1,
        };
        assert_eq!(
            build(id(1), &[], &[original])
                .with_sharing_administrators(&administrator)
                .shown_stale(output),
            told_reasons
        );
        assert_eq!(
            build(id(1), &[], &[original])
                .with_sharing_administrators(&SharingAdministrators::default())
                .shown_stale(output),
            neutral
        );
        assert_eq!(
            build(id(1), &[], &[])
                .with_sharing_administrators(&administrator)
                .shown_stale(output),
            neutral,
            "an administrator who cannot see the original is not told"
        );
        // A reason already withdrawn is not repeated.
        let both = AiImpact {
            stale: BTreeMap::from([(
                output,
                vec![
                    AiStaleReasonWire::SourceWithdrawn,
                    AiStaleReasonWire::SourceDeletionRequested,
                ],
            )]),
            deletion_derived: BTreeMap::from([(output, BTreeSet::from([original]))]),
            ..AiImpact::default()
        };
        assert_eq!(
            both.shown_stale(output),
            [AiStaleReasonWire::SourceWithdrawn]
        );
        // An output that is not withheld shows `stale` unchanged.
        assert_eq!(
            stranger.shown_stale(id(99)),
            Vec::<AiStaleReasonWire>::new()
        );
    }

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

    #[test]
    fn a_requested_import_names_every_version_mark_observation_and_stream_event() {
        use crate::{
            canonicalize, Actor, ActorKind, ConnectorKind, ConnectorSource, ConnectorVersion,
            ContentDigest, ContentRef, ConversationSource, ConversationUnit, EventHeader,
            MaterialAudience, MaterialDeletionRequested, MaterialRegistered, MaterialRevised,
            MaterialUpstreamChanged, OnlineFormat, SourceBoundary,
        };
        let id = Uuid::from_u128;
        let (topic, material, owner) = (id(1), id(2), id(3));
        let reference = |n: u128| ContentRef {
            content_id: id(n),
            version: 1,
        };
        // A Slack-shaped source: its scope and label are stored text too.
        let source = |marker: Option<ContentRef>, text: &str| ConnectorSource {
            kind: ConnectorKind::Slack,
            connection: "fake-slack".into(),
            provider: reference(300),
            boundary: SourceBoundary::PrivateChannel,
            collected_at_micros: 1,
            version: Some(ConnectorVersion::ContentDigest),
            format: Some(OnlineFormat::Conversation),
            body_sha256: Some(ContentDigest::of(text.as_bytes())),
            issue: None,
            revision: marker,
            grant: None,
            git: None,
            conversation: Some(ConversationSource {
                unit: ConversationUnit::Thread,
                scope: reference(310),
                label: reference(311),
                messages: 4,
                speakers: 3,
            }),
        };
        let recorded = |seed: u128, event: DomainEvent| RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: id(1000 + seed),
                causation_id: id(90),
                correlation_id: id(90),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: owner.to_string(),
                },
                recorded_at: 100,
                stream_id: material,
                payload: canonicalize(&event),
            },
            event,
        };
        let events = vec![
            recorded(
                1,
                DomainEvent::MaterialRegistered(MaterialRegistered {
                    schema_version: 1,
                    material_id: material,
                    topic_id: topic,
                    title: reference(100),
                    body: reference(101),
                    original_location: Some(reference(102)),
                    source_revision: Some(reference(103)),
                    authored_at_micros: None,
                    audience: MaterialAudience::Registrant,
                    registered_by: owner,
                    attachment: None,
                    offline: None,
                    connector: Some(source(None, "first")),
                }),
            ),
            recorded(
                2,
                DomainEvent::MaterialRevised(MaterialRevised {
                    schema_version: 1,
                    material_id: material,
                    topic_id: topic,
                    version: 2,
                    body: reference(110),
                    reason: reference(111),
                    revised_by: owner,
                    attachment: None,
                    connector: Some(source(Some(reference(112)), "second")),
                }),
            ),
            recorded(
                3,
                DomainEvent::MaterialUpstreamChanged(MaterialUpstreamChanged {
                    schema_version: 1,
                    material_id: material,
                    topic_id: topic,
                    observed_by: owner,
                    compared_version: 2,
                    body: reference(120),
                    connector: source(Some(reference(121)), "third"),
                    reviewed_at_source: None,
                }),
            ),
            recorded(
                4,
                DomainEvent::MaterialDeletionRequested(MaterialDeletionRequested {
                    schema_version: 1,
                    topic_id: topic,
                    material_id: material,
                    material_version: 2,
                    requested_by: owner,
                }),
            ),
        ];
        let event_ids: BTreeSet<Uuid> = events.iter().map(|e| e.header.event_id).collect();
        let snapshot = WorkbenchSnapshot {
            access: crate::TopicAccessSnapshot {
                facts: crate::TopicAccessFacts {
                    topic_id: topic,
                    members: BTreeSet::from([owner]),
                    related: BTreeSet::new(),
                    version: 1,
                },
                authorization_position: crate::LedgerPosition(10),
            },
            events,
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        };
        let fold = crate::services::workbench::Fold::from_snapshot(&snapshot);
        let originals = deleted_originals(&snapshot, &fold, false);
        let original = &originals[&material];
        // Registration text, each version's body and marker, the range and its
        // label, and the observation's body and marker.
        for (name, content) in [
            ("title", 100),
            ("registered body", 101),
            ("location", 102),
            ("source marker", 103),
            ("second body", 110),
            ("second marker", 112),
            ("conversation scope", 310),
            ("conversation label", 311),
            ("observed body", 120),
            ("observed marker", 121),
        ] {
            assert!(original.content_ids.contains(&id(content)), "{name}");
        }
        assert_eq!(original.event_ids, event_ids, "every event of the stream");
    }
}
