// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What a meaning correction reaches (S-06, S-09, S-02, attention, S-10): a
//! pure read of the ledger that every surface and the correcting command
//! share, so they cannot disagree.
//!
//! A correction `E` (a `MeaningCorrected` event) reaches only the targets of
//! the links that were active on `(concept, meaning)` just before `E` and
//! point at a version no newer than the one `E` corrected, plus the
//! `DependsOn` relations that were active just before `E` and end at that
//! meaning (one step, for display only). Nothing is inferred, followed
//! transitively or compared by spelling, a link's condition and sources take
//! no part, and a link, relation or correction recorded after `E` never moves
//! `E`'s reach (history is kept). One pass over the ledger folds the concept
//! stream and the premise graph together, so `E` is judged against the
//! decision context that stood just before it.
use super::WorkbenchError;
use crate::{ContentRef, DomainEvent, PremiseGraph, Uuid, WorkbenchSnapshot};
use ideapot_domain::concept::{
    self, concept_stream_id, ConceptEvent, ConceptState, LinkTarget, RelationType,
};
use std::collections::{BTreeMap, BTreeSet};

/// Whether a correction reaches the decision (the current decision wording,
/// the current official record or a claim of a premise chain of either).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum DecisionReach {
    /// A recorded link reaches the decision.
    Reached {
        /// The linked claims that are in a premise chain, ascending.
        claims: Vec<Uuid>,
        /// Every watched wording version reached, ascending.
        wording_versions: Vec<u64>,
        /// The current official version when a link points at it.
        official_versions: Vec<u64>,
    },
    /// A linked claim is not in the (truncated) premise chain that was
    /// followed, so whether it reaches the decision is not known.
    Undetermined,
    /// No recorded link reaches the decision.
    None,
}

/// The targets one correction reaches, by identifier only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reach {
    /// Linked claims with the claim version each link recorded, by claim id.
    pub claims: Vec<(Uuid, u64)>,
    /// Linked decision wording versions, ascending.
    pub wordings: Vec<u64>,
    /// Linked official versions, ascending.
    pub officials: Vec<u64>,
    /// Linked client statements `(number, version)`, ascending.
    pub statements: Vec<(u64, u64)>,
    /// Meanings that depend on the corrected meaning, one step, ascending.
    pub dependents: Vec<(u64, u64)>,
    pub decision: DecisionReach,
}

impl Reach {
    /// Whether some active link reaches a claim, a decision wording or an
    /// official record: what the decision judgement reads.
    pub(crate) fn links_decision_context(&self) -> bool {
        !self.claims.is_empty() || !self.wordings.is_empty() || !self.officials.is_empty()
    }

    /// Whether some active link at all (a claim, the decision wording, the
    /// official record or a client statement) ties the meaning to a target:
    /// a correction of such a meaning declares the decision context's
    /// streams whether or not it reaches the decision.
    pub(crate) fn has_links(&self) -> bool {
        self.links_decision_context() || !self.statements.is_empty()
    }

    /// The reach of correcting `(concept, meaning)` from `previous_version`
    /// in `state` against the decision context of `graph`.
    pub(crate) fn of(
        state: &ConceptState,
        graph: &PremiseGraph,
        concept: u64,
        meaning: u64,
        previous_version: u64,
    ) -> Self {
        let mut claims = BTreeMap::new();
        let mut wordings = BTreeSet::new();
        let mut officials = BTreeSet::new();
        let mut statements = BTreeSet::new();
        for record in &state.links {
            let end = record.current.meaning;
            if !record.is_active()
                || end.concept != concept
                || end.meaning != meaning
                || end.version > previous_version
            {
                continue;
            }
            match record.current.target {
                LinkTarget::Claim { claim_id, version } => {
                    claims
                        .entry(claim_id)
                        .and_modify(|linked: &mut u64| *linked = (*linked).max(version))
                        .or_insert(version);
                }
                LinkTarget::Decision { wording_version } => {
                    wordings.insert(wording_version);
                }
                LinkTarget::Official {
                    official_version, ..
                } => {
                    officials.insert(official_version);
                }
                LinkTarget::Statement { statement, version } => {
                    statements.insert((statement, version));
                }
            }
        }
        let dependents = state
            .relations
            .iter()
            .filter(|record| {
                record.is_active()
                    && record.current.relation_type == RelationType::DependsOn
                    && record.current.to.concept == concept
                    && record.current.to.meaning == meaning
                    && record.current.to.version <= previous_version
            })
            .map(|record| (record.current.from.concept, record.current.from.meaning))
            .collect::<BTreeSet<_>>();
        let mut reach = Self {
            claims: claims.into_iter().collect(),
            wordings: wordings.into_iter().collect(),
            officials: officials.into_iter().collect(),
            statements: statements.into_iter().collect(),
            dependents: dependents.into_iter().collect(),
            decision: DecisionReach::None,
        };
        reach.decision = reach.judge(graph);
        reach
    }

    /// The decision judgement on `graph` (the premise graph just before the
    /// correction): reached by a linked wording that is the current wording
    /// or the current official record's wording, a linked official version
    /// that is the current official record, or a linked claim in a premise
    /// chain of either; undetermined when a linked claim is outside a chain
    /// that was cut short; otherwise not reached.
    fn judge(&self, graph: &PremiseGraph) -> DecisionReach {
        let targets = graph.targets();
        let watched: BTreeSet<u64> = targets
            .iter()
            .map(|target| target.wording_version)
            .collect();
        let mut wording_versions: BTreeSet<u64> = self
            .wordings
            .iter()
            .copied()
            .filter(|wording| watched.contains(wording))
            .collect();
        let mut official_versions = Vec::new();
        if let Some(current) = graph.official() {
            if self.officials.contains(&current.official_version) {
                official_versions.push(current.official_version);
                wording_versions.insert(current.wording_version);
            }
        }
        let mut claims = Vec::new();
        let mut outside = false;
        for (claim, _) in &self.claims {
            match graph.claim_hit(*claim) {
                Some(hit) => {
                    claims.push(*claim);
                    wording_versions.extend(hit.wording_versions);
                }
                None => outside = true,
            }
        }
        if !claims.is_empty() || !wording_versions.is_empty() || !official_versions.is_empty() {
            return DecisionReach::Reached {
                claims,
                wording_versions: wording_versions.into_iter().collect(),
                official_versions,
            };
        }
        if outside
            && targets
                .iter()
                .any(|target| graph.chain(&target.premises).truncated)
        {
            return DecisionReach::Undetermined;
        }
        DecisionReach::None
    }
}

/// Every recorded version of every link names a target tuple its target's own
/// history holds (the 7.6 rule); anything else is a storage fault.
pub(crate) fn validate_links(
    snapshot: &WorkbenchSnapshot,
    state: &ConceptState,
) -> Result<(), WorkbenchError> {
    let fold = crate::services::workbench::Fold::from_snapshot(snapshot);
    let relay = crate::services::client_relay::fold_client_relay(snapshot)?;
    let targets = super::targets::Targets::of(snapshot, &fold, &relay)?;
    for record in &state.links {
        for version in record.versions() {
            targets.validate(&version.target)?;
        }
    }
    Ok(())
}

/// One `MeaningCorrected` event of the ledger with what it reached.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct CorrectionReach {
    pub event_id: Uuid,
    /// The event's position in the snapshot.
    pub position: usize,
    pub concept: u64,
    pub meaning: u64,
    pub previous_version: u64,
    pub version: u64,
    pub author: Uuid,
    pub reason: ContentRef,
    pub reach: Reach,
}

/// A claim whose active link points at an earlier version of a meaning that
/// was corrected since, with no review of the claim after that correction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct StaleMeaning {
    pub concept: u64,
    pub meaning: u64,
    pub linked_version: u64,
    pub current_version: u64,
    /// The newest correction of the meaning: the event, its position and its
    /// recording time.
    pub correction: Uuid,
    pub recorded_at: i64,
}

/// Every correction of the topic's meanings in ledger order with its reach,
/// and the claims whose links are stale: the one shared judgement.
#[derive(Default)]
pub(crate) struct ConceptImpact {
    pub state: ConceptState,
    pub corrections: Vec<CorrectionReach>,
    by_event: BTreeMap<Uuid, usize>,
    stale: BTreeMap<Uuid, Vec<StaleMeaning>>,
    /// The position of each claim's newest review in the snapshot.
    last_review: BTreeMap<Uuid, usize>,
}

impl ConceptImpact {
    /// One ledger pass. A stored concept event the domain refuses is a
    /// storage fault (`Unavailable`), never skipped.
    pub(crate) fn of(snapshot: &WorkbenchSnapshot) -> Result<Self, WorkbenchError> {
        Self::pass(snapshot, true)
    }

    /// [`Self::of`] without the target validity check, for hand-built ledgers
    /// whose targets have no history.
    #[cfg(test)]
    pub(crate) fn of_unvalidated(snapshot: &WorkbenchSnapshot) -> Result<Self, WorkbenchError> {
        Self::pass(snapshot, false)
    }

    fn pass(snapshot: &WorkbenchSnapshot, validate: bool) -> Result<Self, WorkbenchError> {
        let topic_id = snapshot.access.facts.topic_id;
        let stream_id = concept_stream_id(topic_id);
        // A topic with no concept fact has nothing to fold or judge.
        if !snapshot
            .events
            .iter()
            .any(|record| matches!(record.event, DomainEvent::Concept(_)))
        {
            return Ok(Self::default());
        }
        let mut state = ConceptState::default();
        let mut graph = PremiseGraph::default();
        let mut corrections = Vec::new();
        let mut by_event = BTreeMap::new();
        let mut last_correction: BTreeMap<(u64, u64), (Uuid, i64, usize)> = BTreeMap::new();
        let mut last_review: BTreeMap<Uuid, usize> = BTreeMap::new();
        for (position, recorded) in snapshot.events.iter().enumerate() {
            match &recorded.event {
                DomainEvent::Concept(event) => {
                    if recorded.header.stream_id != stream_id || event.topic_id() != topic_id {
                        return Err(WorkbenchError::Unavailable);
                    }
                    let judged = match event {
                        ConceptEvent::MeaningCorrected(corrected) => Some((
                            corrected,
                            Reach::of(
                                &state,
                                &graph,
                                corrected.concept,
                                corrected.meaning,
                                corrected.previous_version,
                            ),
                        )),
                        _ => None,
                    };
                    concept::evolve(&mut state, recorded.header.event_id, event)
                        .map_err(|_| WorkbenchError::Unavailable)?;
                    if let Some((corrected, reach)) = judged {
                        by_event.insert(recorded.header.event_id, corrections.len());
                        last_correction.insert(
                            (corrected.concept, corrected.meaning),
                            (
                                recorded.header.event_id,
                                recorded.header.recorded_at,
                                position,
                            ),
                        );
                        corrections.push(CorrectionReach {
                            event_id: recorded.header.event_id,
                            position,
                            concept: corrected.concept,
                            meaning: corrected.meaning,
                            previous_version: corrected.previous_version,
                            version: corrected.version,
                            author: corrected.author,
                            reason: corrected.reason.clone(),
                            reach,
                        });
                    }
                }
                DomainEvent::ClaimReviewed(review) => {
                    // A review of another topic or off its claim's stream in
                    // this topic's snapshot is a storage fault.
                    if review.topic_id != topic_id || recorded.header.stream_id != review.claim_id {
                        return Err(WorkbenchError::Unavailable);
                    }
                    last_review.insert(review.claim_id, position);
                }
                _ => {}
            }
            graph.evolve(&recorded.event);
        }
        let mut stale: BTreeMap<Uuid, Vec<StaleMeaning>> = BTreeMap::new();
        for record in &state.links {
            let LinkTarget::Claim { claim_id, .. } = record.current.target else {
                continue;
            };
            if !record.is_active() {
                continue;
            }
            let end = record.current.meaning;
            let current = state
                .meaning(end.concept, end.meaning)
                .ok_or(WorkbenchError::Unavailable)?
                .current
                .version;
            if end.version >= current {
                continue;
            }
            let (correction, recorded_at, at) = *last_correction
                .get(&(end.concept, end.meaning))
                .ok_or(WorkbenchError::Unavailable)?;
            if last_review
                .get(&claim_id)
                .is_some_and(|review| *review > at)
            {
                continue;
            }
            let entry = StaleMeaning {
                concept: end.concept,
                meaning: end.meaning,
                linked_version: end.version,
                current_version: current,
                correction,
                recorded_at,
            };
            let entries = stale.entry(claim_id).or_default();
            if !entries.contains(&entry) {
                entries.push(entry);
            }
        }
        for entries in stale.values_mut() {
            entries.sort_unstable();
        }
        // A reach is only as good as the links it follows: every recorded
        // target tuple must be in its target's own history, or the whole pass
        // (and so any command or read that judges a reach) is `Unavailable`.
        if validate
            && corrections
                .iter()
                .any(|correction| correction.reach.has_links())
        {
            validate_links(snapshot, &state)?;
        }
        Ok(Self {
            state,
            corrections,
            by_event,
            stale,
            last_review,
        })
    }

    /// The correction recorded by the event `event_id`.
    pub(crate) fn correction(&self, event_id: Uuid) -> Option<&CorrectionReach> {
        self.by_event
            .get(&event_id)
            .and_then(|index| self.corrections.get(*index))
    }

    /// Whether `claim_id` still has an active link to meaning
    /// `(concept, meaning)` at a version older than `version`: the review the
    /// correction that recorded `version` asked of it is still open (a relink
    /// to the current version or a retraction ends it without a review).
    pub(crate) fn link_pending(
        &self,
        claim_id: Uuid,
        (concept, meaning): (u64, u64),
        version: u64,
    ) -> bool {
        self.state.links.iter().any(|record| {
            record.is_active()
                && matches!(record.current.target, LinkTarget::Claim { claim_id: linked, .. } if linked == claim_id)
                && record.current.meaning.concept == concept
                && record.current.meaning.meaning == meaning
                && record.current.meaning.version < version
        })
    }

    /// Whether the claim was reviewed after the snapshot position `position`.
    pub(crate) fn reviewed_since(&self, claim_id: Uuid, position: usize) -> bool {
        self.last_review
            .get(&claim_id)
            .is_some_and(|review| *review > position)
    }

    /// The links of `claim_id` that still point at an earlier meaning
    /// version with no review since, in `(concept, meaning)` order.
    pub(crate) fn stale_for(&self, claim_id: Uuid) -> &[StaleMeaning] {
        self.stale.get(&claim_id).map_or(&[][..], Vec::as_slice)
    }
}

#[cfg(test)]
mod tests;
