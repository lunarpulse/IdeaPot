// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Decision premises: the topic claims a decision wording depends on, their
//! `DependsOn` closure (the premise chain) and the materials those claims cite.
//!
//! Everything here is recomputed from the ledger; nothing about chains or paths
//! is stored in events. People link premises; nothing is inferred.
use super::AgreementError;
use crate::claim::{EpistemicState, MaterialCitation, RelationKind};
use crate::topic::ContentRef;
use crate::DomainEvent;
use ideapot_kernel::Uuid;
use std::collections::{BTreeMap, BTreeSet, VecDeque};

/// Most premises one decision wording version may link.
pub const MAX_PREMISES: usize = 8;
/// Deepest `DependsOn` step followed from a premise (premises are depth 0).
pub const MAX_CHAIN_DEPTH: usize = 8;
/// Most claims one premise chain holds, premises included.
pub const MAX_CHAIN_CLAIMS: usize = 64;

/// Current facts of one topic claim, folded from its record and reviews.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PremiseClaim {
    pub claim_id: Uuid,
    pub body: ContentRef,
    pub state: EpistemicState,
    /// A review without a condition keeps the previous condition.
    pub condition: Option<ContentRef>,
    /// The current citations; a review replaces them.
    pub citations: Vec<MaterialCitation>,
}

/// The current official record, as far as premise targets need it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PremiseOfficial {
    pub official_version: u64,
    pub wording_version: u64,
    pub topic_version: u64,
}

/// One wording version whose premise chain is watched for changes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PremiseTarget {
    pub wording_version: u64,
    /// Linked premises in topic claim record order; may be empty.
    pub premises: Vec<Uuid>,
}

/// One claim of a premise chain, in breadth-first discovery order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChainClaim {
    pub claim_id: Uuid,
    /// 0 for a premise, otherwise the `DependsOn` steps from the nearest premise.
    pub depth: usize,
    /// The claim this one was first reached from; `None` for a premise.
    pub parent: Option<Uuid>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PremiseChain {
    pub claims: Vec<ChainClaim>,
    /// Material ids currently cited by any claim of the chain.
    pub materials: BTreeSet<Uuid>,
    /// Some dependency was not followed because of the depth or size cap.
    pub truncated: bool,
}

impl PremiseChain {
    pub fn contains(&self, claim_id: Uuid) -> bool {
        self.claims.iter().any(|claim| claim.claim_id == claim_id)
    }

    /// Premise → … → `claim_id` along first-discovery parents.
    pub fn path_to(&self, claim_id: Uuid) -> Option<Vec<Uuid>> {
        let mut path = Vec::new();
        let mut next = Some(claim_id);
        while let Some(id) = next {
            let claim = self.claims.iter().find(|claim| claim.claim_id == id)?;
            path.push(id);
            next = claim.parent;
        }
        path.reverse();
        Some(path)
    }
}

/// How a changed claim or material reaches the watched wording versions.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PremiseHit {
    /// Every target wording version whose chain is reached, ascending.
    pub wording_versions: Vec<u64>,
    /// First element of `path`.
    pub premise: Uuid,
    /// Premise → … → the changed claim, or the claim citing the material.
    pub path: Vec<Uuid>,
    /// The changed material, for a material hit.
    pub material: Option<Uuid>,
}

/// Premise facts of one topic, folded from its snapshot events in ledger order.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PremiseGraph {
    topic_id: Option<Uuid>,
    claims: Vec<PremiseClaim>,
    index: BTreeMap<Uuid, usize>,
    /// `ClaimRelated.claim_id` → `related_claim_id` for `DependsOn`, ledger order.
    depends_on: BTreeMap<Uuid, Vec<Uuid>>,
    wordings: BTreeMap<u64, Vec<Uuid>>,
    current_wording: Option<u64>,
    official: Option<PremiseOfficial>,
}

fn topic_of(event: &DomainEvent) -> Option<Uuid> {
    match event {
        DomainEvent::TopicOpened(e) => Some(e.topic_id),
        DomainEvent::ClaimRecorded(e) => Some(e.topic_id),
        DomainEvent::ClaimReviewed(e) => Some(e.topic_id),
        DomainEvent::ClaimRelated(e) => Some(e.topic_id),
        DomainEvent::DecisionProposed(e) => Some(e.topic_id),
        DomainEvent::DecisionRevised(e) => Some(e.topic_id),
        DomainEvent::DecisionOfficialized(e) => Some(e.topic_id),
        _ => None,
    }
}

impl PremiseGraph {
    /// Fold one event. The graph belongs to the topic of the first topic,
    /// claim or decision event it sees; events of any other topic are ignored.
    pub fn evolve(&mut self, event: &DomainEvent) {
        let Some(topic_id) = topic_of(event) else {
            return;
        };
        if *self.topic_id.get_or_insert(topic_id) != topic_id {
            return;
        }
        match event {
            DomainEvent::ClaimRecorded(e) if !self.index.contains_key(&e.claim_id) => {
                self.index.insert(e.claim_id, self.claims.len());
                self.claims.push(PremiseClaim {
                    claim_id: e.claim_id,
                    body: e.body.clone(),
                    state: e.state,
                    condition: e.condition.clone(),
                    citations: e.evidence.clone(),
                });
            }
            DomainEvent::ClaimReviewed(e) => {
                if let Some(claim) = self
                    .index
                    .get(&e.claim_id)
                    .and_then(|index| self.claims.get_mut(*index))
                {
                    claim.state = e.state;
                    claim.citations.clone_from(&e.evidence);
                    if let Some(condition) = &e.condition {
                        claim.condition = Some(condition.clone());
                    }
                }
            }
            DomainEvent::ClaimRelated(e)
                if e.kind == RelationKind::DependsOn
                    && self.index.contains_key(&e.claim_id)
                    && self.index.contains_key(&e.related_claim_id) =>
            {
                self.depends_on
                    .entry(e.claim_id)
                    .or_default()
                    .push(e.related_claim_id);
            }
            DomainEvent::DecisionProposed(e) => {
                self.wordings
                    .insert(1, e.premises.clone().unwrap_or_default());
                self.current_wording = Some(1);
            }
            DomainEvent::DecisionRevised(e) => {
                self.wordings
                    .insert(e.wording_version, e.premises.clone().unwrap_or_default());
                self.current_wording = Some(e.wording_version);
            }
            DomainEvent::DecisionOfficialized(e) => {
                self.official = Some(PremiseOfficial {
                    official_version: e.official_version,
                    wording_version: e.wording_version,
                    topic_version: e.topic_version,
                });
            }
            _ => {}
        }
    }

    pub fn topic_id(&self) -> Option<Uuid> {
        self.topic_id
    }

    /// The topic's claim ids in record order: the only linkable premises.
    pub fn topic_claims(&self) -> Vec<Uuid> {
        self.claims.iter().map(|claim| claim.claim_id).collect()
    }

    /// The topic's claims in record order.
    pub fn claims(&self) -> &[PremiseClaim] {
        &self.claims
    }

    pub fn claim(&self, claim_id: Uuid) -> Option<&PremiseClaim> {
        self.index
            .get(&claim_id)
            .and_then(|index| self.claims.get(*index))
    }

    pub fn current_wording_version(&self) -> Option<u64> {
        self.current_wording
    }

    /// Linked premises of one wording version; empty when none or unknown.
    pub fn premises(&self, wording_version: u64) -> &[Uuid] {
        self.wordings
            .get(&wording_version)
            .map_or(&[][..], Vec::as_slice)
    }

    pub fn official(&self) -> Option<PremiseOfficial> {
        self.official
    }

    /// Breadth-first `DependsOn` closure from the premises (depth 0, given
    /// order), edges in ledger order, each claim once. Claims deeper than
    /// `MAX_CHAIN_DEPTH` or beyond `MAX_CHAIN_CLAIMS` are left out and mark the
    /// chain truncated. Ids that are not claims of this topic are ignored.
    pub fn chain(&self, premises: &[Uuid]) -> PremiseChain {
        let mut chain = PremiseChain::default();
        let mut visited = BTreeSet::new();
        let mut queue = VecDeque::new();
        for premise in premises {
            if !self.index.contains_key(premise) || visited.contains(premise) {
                continue;
            }
            if chain.claims.len() >= MAX_CHAIN_CLAIMS {
                chain.truncated = true;
                continue;
            }
            visited.insert(*premise);
            chain.claims.push(ChainClaim {
                claim_id: *premise,
                depth: 0,
                parent: None,
            });
            queue.push_back((*premise, 0));
        }
        while let Some((claim_id, depth)) = queue.pop_front() {
            for next in self.depends_on.get(&claim_id).into_iter().flatten() {
                if visited.contains(next) {
                    continue;
                }
                if depth >= MAX_CHAIN_DEPTH || chain.claims.len() >= MAX_CHAIN_CLAIMS {
                    chain.truncated = true;
                    continue;
                }
                visited.insert(*next);
                chain.claims.push(ChainClaim {
                    claim_id: *next,
                    depth: depth + 1,
                    parent: Some(claim_id),
                });
                queue.push_back((*next, depth + 1));
            }
        }
        for member in &chain.claims {
            if let Some(claim) = self.claim(member.claim_id) {
                chain
                    .materials
                    .extend(claim.citations.iter().map(|citation| citation.material_id));
            }
        }
        chain
    }

    /// The current wording version and the current official record's wording
    /// version (one entry when they are the same), ascending. Earlier and never
    /// official wordings are not watched.
    pub fn targets(&self) -> Vec<PremiseTarget> {
        let versions: BTreeSet<u64> = self
            .current_wording
            .into_iter()
            .chain(self.official.map(|official| official.wording_version))
            .collect();
        versions
            .into_iter()
            .map(|wording_version| PremiseTarget {
                wording_version,
                premises: self.premises(wording_version).to_vec(),
            })
            .collect()
    }

    /// Every claim of every target chain: the claim streams a change decision reads.
    pub fn target_claims(&self) -> BTreeSet<Uuid> {
        self.targets()
            .iter()
            .flat_map(|target| self.chain(&target.premises).claims)
            .map(|claim| claim.claim_id)
            .collect()
    }

    /// Whether a change of this claim reaches a target chain; the path comes
    /// from the newest reached target.
    pub fn claim_hit(&self, claim_id: Uuid) -> Option<PremiseHit> {
        self.hit(|candidate| candidate == claim_id, None, None)
    }

    /// [`Self::claim_hit`] explained by the chain of `wording_version`: `None`
    /// unless that wording is a reached target.
    pub fn claim_hit_in(&self, claim_id: Uuid, wording_version: u64) -> Option<PremiseHit> {
        self.hit(
            |candidate| candidate == claim_id,
            None,
            Some(wording_version),
        )
    }

    /// Whether a change of this material, cited by a chain claim, reaches a
    /// target; the path comes from the newest reached target.
    pub fn material_hit(&self, material_id: Uuid) -> Option<PremiseHit> {
        self.hit(self.cites(material_id), Some(material_id), None)
    }

    /// [`Self::material_hit`] explained by the chain of `wording_version`:
    /// `None` unless that wording is a reached target.
    pub fn material_hit_in(&self, material_id: Uuid, wording_version: u64) -> Option<PremiseHit> {
        self.hit(
            self.cites(material_id),
            Some(material_id),
            Some(wording_version),
        )
    }

    /// Matches a claim that currently cites the material.
    fn cites(&self, material_id: Uuid) -> impl Fn(Uuid) -> bool + '_ {
        move |candidate| {
            self.claim(candidate).is_some_and(|claim| {
                claim
                    .citations
                    .iter()
                    .any(|citation| citation.material_id == material_id)
            })
        }
    }

    /// A target is reached when a claim of its (capped) chain matches. The
    /// path comes from the explaining target: `explain` when given, otherwise
    /// the newest reached target, so the current wording's own premises
    /// explain the hit whenever its chain is reached. Within it, the first
    /// premise in stored order that reaches a match gives its shortest path.
    /// `wording_versions` lists every reached target either way.
    fn hit(
        &self,
        matches: impl Fn(Uuid) -> bool,
        material: Option<Uuid>,
        explain: Option<u64>,
    ) -> Option<PremiseHit> {
        let mut wording_versions = Vec::new();
        let mut path = None;
        for target in self.targets().iter().rev() {
            let chain = self.chain(&target.premises);
            if !chain.claims.iter().any(|claim| matches(claim.claim_id)) {
                continue;
            }
            wording_versions.push(target.wording_version);
            if path.is_none()
                && explain.is_none_or(|wording_version| wording_version == target.wording_version)
            {
                let members: BTreeSet<Uuid> =
                    chain.claims.iter().map(|claim| claim.claim_id).collect();
                path = target
                    .premises
                    .iter()
                    .filter(|premise| members.contains(*premise))
                    .find_map(|premise| self.premise_path(*premise, &members, &matches));
            }
        }
        let path = path?;
        let premise = *path.first()?;
        wording_versions.reverse();
        Some(PremiseHit {
            wording_versions,
            premise,
            path,
            material,
        })
    }

    /// Breadth-first from one premise over chain members only, edges in ledger
    /// order, at most `MAX_CHAIN_DEPTH` steps: the shortest path to the first
    /// matching claim.
    fn premise_path(
        &self,
        premise: Uuid,
        members: &BTreeSet<Uuid>,
        matches: &impl Fn(Uuid) -> bool,
    ) -> Option<Vec<Uuid>> {
        let mut parents: BTreeMap<Uuid, Option<Uuid>> = BTreeMap::from([(premise, None)]);
        let mut queue = VecDeque::from([(premise, 0)]);
        while let Some((claim_id, depth)) = queue.pop_front() {
            if matches(claim_id) {
                let mut path = vec![claim_id];
                let mut next = parents.get(&claim_id).copied().flatten();
                while let Some(parent) = next {
                    path.push(parent);
                    next = parents.get(&parent).copied().flatten();
                }
                path.reverse();
                return Some(path);
            }
            if depth >= MAX_CHAIN_DEPTH {
                continue;
            }
            for next in self.depends_on.get(&claim_id).into_iter().flatten() {
                if members.contains(next) && !parents.contains_key(next) {
                    parents.insert(*next, Some(claim_id));
                    queue.push_back((*next, depth + 1));
                }
            }
        }
        None
    }
}

/// Validate a requested premise set: ① duplicates ② ids that are not claims of
/// this topic (unknown and foreign ids alike) ③ more than `MAX_PREMISES`. An
/// empty request is `None`; otherwise the set in topic claim record order.
pub fn normalize_premises(
    requested: &[Uuid],
    topic_claims_in_order: &[Uuid],
) -> Result<Option<Vec<Uuid>>, AgreementError> {
    let mut chosen = BTreeSet::new();
    if !requested.iter().all(|id| chosen.insert(*id)) {
        return Err(AgreementError::DuplicatePremise);
    }
    if !requested
        .iter()
        .all(|id| topic_claims_in_order.contains(id))
    {
        return Err(AgreementError::InvalidPremise);
    }
    if requested.len() > MAX_PREMISES {
        return Err(AgreementError::TooManyPremises);
    }
    if requested.is_empty() {
        return Ok(None);
    }
    Ok(Some(
        topic_claims_in_order
            .iter()
            .filter(|id| chosen.remove(*id))
            .copied()
            .collect(),
    ))
}
