// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Decision premise links (story 5.4): the same-batch reaction of workbench
//! commands that change a premise chain, and verified, viewer-scoped reads of
//! recorded premise changes. Chains and paths are never stored; they are
//! recomputed from the ledger with [`PremiseGraph`].
use std::collections::{BTreeMap, BTreeSet};

use ideapot_domain::agreement::decision_stream_id;
use ideapot_wire::agreement::{DecisionPremiseWire, PremiseChangeWire};

use super::context_reason::excerpt;
use super::workbench::{state_label, WorkbenchError};
use crate::{
    AccessReadPort, AccessService, ChangeCause, ChangeCauseKind, ChangeTarget, ContentRef,
    ContentStorePort, DomainEvent, EpistemicState, MaterialAudience, ObjectionStatus, PremiseGraph,
    PremiseHit, Uuid, WorkbenchSnapshot,
};

/// Folds every snapshot event, in ledger order, into the topic's premise graph.
pub fn premise_graph(snapshot: &WorkbenchSnapshot) -> PremiseGraph {
    let mut graph = PremiseGraph::default();
    for record in &snapshot.events {
        graph.evolve(&record.event);
    }
    graph
}

/// The premise-relevant fact of one workbench command, judged on its s1 graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PremiseSource {
    /// An ordinary review. `condition_changed` is whether the review states a
    /// condition whose text differs from the claim's current one; a review
    /// without a condition keeps the earlier condition.
    Review {
        claim_id: Uuid,
        state: EpistemicState,
        condition_changed: bool,
    },
    /// An accepted objection's correction of a claim (story 3.11).
    Correction { claim_id: Uuid },
    /// A material revision, withdrawal or lost access.
    Material {
        material_id: Uuid,
        audience: MaterialAudience,
    },
}

/// Everything the pure premise reaction judges.
#[derive(Debug, Clone, Copy)]
pub struct PremiseReactionRequest<'a> {
    pub topic_id: Uuid,
    /// The graph of the command's s1 snapshot, before the source event.
    pub graph: &'a PremiseGraph,
    pub source: PremiseSource,
    /// The header event id of the batch's source event (batch index 0).
    pub source_event_id: Uuid,
}

/// The `PremiseChanged` reaction of one command.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PremiseReaction {
    pub cause: ChangeCause,
    /// The current official version when its wording's chain is hit.
    pub official_version: Option<u64>,
}

/// The cause of every premise-change advance of `topic_id` from `event_id`.
pub fn premise_cause(topic_id: Uuid, event_id: Uuid) -> ChangeCause {
    ChangeCause {
        kind: ChangeCauseKind::PremiseChanged,
        target: ChangeTarget::Decision {
            id: decision_stream_id(topic_id),
        },
        event_id,
    }
}

/// Decides whether the command's source changes a target premise chain: a
/// chain claim's state or condition text changes in a review, a chain claim is
/// corrected after an objection, or a Topic members material the chain cites
/// changes. Only-me materials, unlinked claims and evidence-only reviews never
/// react.
pub fn premise_reaction(request: &PremiseReactionRequest<'_>) -> Option<PremiseReaction> {
    let graph = request.graph;
    let hit = match request.source {
        PremiseSource::Review {
            claim_id,
            state,
            condition_changed,
        } => {
            let claim = graph.claim(claim_id)?;
            if claim.state == state && !condition_changed {
                return None;
            }
            graph.claim_hit(claim_id)?
        }
        PremiseSource::Correction { claim_id } => graph.claim_hit(claim_id)?,
        PremiseSource::Material {
            material_id,
            audience,
        } => {
            if audience != MaterialAudience::TopicMembers {
                return None;
            }
            graph.material_hit(material_id)?
        }
    };
    let official_version = graph
        .official()
        .filter(|official| hit.wording_versions.contains(&official.wording_version))
        .map(|official| official.official_version);
    Some(PremiseReaction {
        cause: premise_cause(request.topic_id, request.source_event_id),
        official_version,
    })
}

/// Streams a trigger-capable command read to judge premises (AD-2), whether
/// or not it triggers: the decision stream at its s1 version (0 without a
/// decision) and every claim of the target chains (`PremiseGraph::target_claims`)
/// at its s1 version.
pub fn premise_declarations(
    topic_id: Uuid,
    target_claims: &BTreeSet<Uuid>,
    versions: &BTreeMap<Uuid, u64>,
) -> Vec<(Uuid, u64)> {
    let decision = decision_stream_id(topic_id);
    let mut declared = Vec::with_capacity(target_claims.len() + 1);
    declared.push((
        decision,
        versions.get(&decision).copied().unwrap_or_default(),
    ));
    declared.extend(
        target_claims
            .iter()
            .map(|&claim| (claim, versions.get(&claim).copied().unwrap_or_default())),
    );
    declared
}

/// What kind of source event a recorded premise change has.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PremiseSourceKind {
    Review,
    MaterialRevised { version: u64 },
    MaterialWithdrawn,
    MaterialAccessLost,
}

/// One verified `PremiseChanged` advance of the topic context.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordedPremiseChange {
    pub cause: ChangeCause,
    /// The topic version of the `TopicContextAdvanced` carrier.
    pub topic_version: u64,
    /// The hit recomputed on the graph just before the source event, its path
    /// explained by the newest reached target ([`recorded_changes`]) or by the
    /// official wording at that time ([`official_changes`]).
    pub hit: PremiseHit,
    /// The reviewed claim's state before the review; `None` for materials.
    pub previous_state: Option<EpistemicState>,
    /// The reviewed claim's new state; `None` for materials.
    pub state: Option<EpistemicState>,
    /// An accepted objection resolution names this review.
    pub corrected: bool,
    pub source: PremiseSourceKind,
    /// The source event's recording time.
    pub recorded_at: i64,
}

struct Carrier {
    cause: ChangeCause,
    topic_version: u64,
    index: usize,
    valid: bool,
}

/// Which reached target explains the path of a recorded change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Explanation {
    /// The newest reached target: the current wording whenever it is reached.
    Newest,
    /// The official wording on the graph just before the source event; a
    /// change that does not reach it is not recorded.
    Official,
}

impl Explanation {
    fn claim_hit(self, graph: &PremiseGraph, claim_id: Uuid) -> Option<PremiseHit> {
        match self {
            Self::Newest => graph.claim_hit(claim_id),
            Self::Official => graph.claim_hit_in(claim_id, graph.official()?.wording_version),
        }
    }

    fn material_hit(self, graph: &PremiseGraph, material_id: Uuid) -> Option<PremiseHit> {
        match self {
            Self::Newest => graph.material_hit(material_id),
            Self::Official => graph.material_hit_in(material_id, graph.official()?.wording_version),
        }
    }
}

/// Every verified premise change of the topic, in topic order. A carrier on
/// the topic stream counts only when its target is this topic's decision, it
/// carries no material, and its source event — a review of a claim of this
/// topic or a Topic members material change — hit a target chain on the graph
/// just before it (a review must change the state, be a correction or state a
/// condition). The graph is folded in one ledger pass. Each path is explained
/// by the newest reached target (S-08, context reasons, attention).
pub fn recorded_changes(snapshot: &WorkbenchSnapshot) -> Vec<RecordedPremiseChange> {
    verified_changes(snapshot, Explanation::Newest)
}

/// The verified premise changes of [`recorded_changes`] whose source reached
/// the chain of the official wording just before it, each explained by that
/// wording's chain (the official view), in the same single ledger pass.
pub fn official_changes(snapshot: &WorkbenchSnapshot) -> Vec<RecordedPremiseChange> {
    verified_changes(snapshot, Explanation::Official)
}

fn verified_changes(
    snapshot: &WorkbenchSnapshot,
    explanation: Explanation,
) -> Vec<RecordedPremiseChange> {
    let topic = snapshot.access.facts.topic_id;
    let decision = decision_stream_id(topic);
    let mut carriers: BTreeMap<Uuid, Carrier> = BTreeMap::new();
    let mut corrected = BTreeSet::new();
    let mut version = 0;
    for (index, record) in snapshot.events.iter().enumerate() {
        if record.header.stream_id == topic {
            version += 1;
        }
        match &record.event {
            DomainEvent::TopicContextAdvanced(event)
                if record.header.stream_id == topic
                    && event.topic_id == topic
                    && version <= snapshot.access.facts.version =>
            {
                let Some(cause) = event
                    .cause
                    .as_ref()
                    .filter(|cause| cause.kind == ChangeCauseKind::PremiseChanged)
                else {
                    continue;
                };
                let valid = event.material_id.is_none()
                    && event.material_version.is_none()
                    && cause.target == ChangeTarget::Decision { id: decision };
                // Every carrier of one cause must verify.
                carriers
                    .entry(cause.event_id)
                    .and_modify(|carrier| carrier.valid &= valid)
                    .or_insert(Carrier {
                        cause: cause.clone(),
                        topic_version: version,
                        index,
                        valid,
                    });
            }
            DomainEvent::ObjectionResolved(event)
                if event.topic_id == topic && event.status == ObjectionStatus::Accepted =>
            {
                if let Some(review) = event.review_event_id {
                    corrected.insert(review);
                }
            }
            _ => {}
        }
    }
    carriers.retain(|_, carrier| carrier.valid);
    if carriers.is_empty() {
        return Vec::new();
    }
    let mut graph = PremiseGraph::default();
    let mut audiences = BTreeMap::new();
    let mut changes = Vec::new();
    for (index, record) in snapshot.events.iter().enumerate() {
        if let Some(carrier) = carriers
            .get(&record.header.event_id)
            .filter(|carrier| index < carrier.index)
        {
            let change = match &record.event {
                DomainEvent::ClaimReviewed(event)
                    if record.header.stream_id == event.claim_id && event.topic_id == topic =>
                {
                    graph.claim(event.claim_id).and_then(|claim| {
                        let previous = claim.state;
                        let is_corrected = corrected.contains(&record.header.event_id);
                        if previous == event.state && !is_corrected && event.condition.is_none() {
                            return None;
                        }
                        Some((
                            explanation.claim_hit(&graph, event.claim_id)?,
                            Some(previous),
                            Some(event.state),
                            is_corrected,
                            PremiseSourceKind::Review,
                        ))
                    })
                }
                DomainEvent::MaterialRevised(event)
                    if record.header.stream_id == event.material_id && event.topic_id == topic =>
                {
                    material_change(
                        &graph,
                        explanation,
                        &audiences,
                        event.material_id,
                        PremiseSourceKind::MaterialRevised {
                            version: event.version,
                        },
                    )
                }
                DomainEvent::MaterialWithdrawn(event)
                    if record.header.stream_id == event.material_id && event.topic_id == topic =>
                {
                    material_change(
                        &graph,
                        explanation,
                        &audiences,
                        event.material_id,
                        PremiseSourceKind::MaterialWithdrawn,
                    )
                }
                DomainEvent::MaterialAccessLost(event)
                    if record.header.stream_id == event.material_id && event.topic_id == topic =>
                {
                    material_change(
                        &graph,
                        explanation,
                        &audiences,
                        event.material_id,
                        PremiseSourceKind::MaterialAccessLost,
                    )
                }
                _ => None,
            };
            if let Some((hit, previous_state, state, corrected, source)) = change {
                changes.push(RecordedPremiseChange {
                    cause: carrier.cause.clone(),
                    topic_version: carrier.topic_version,
                    hit,
                    previous_state,
                    state,
                    corrected,
                    source,
                    recorded_at: record.header.recorded_at,
                });
            }
        }
        if let DomainEvent::MaterialRegistered(event) = &record.event {
            if record.header.stream_id == event.material_id && event.topic_id == topic {
                // The first registration is the material's, as every read
                // (`describe`, `context_reason::material_source`) takes it.
                audiences.entry(event.material_id).or_insert(event.audience);
            }
        }
        graph.evolve(&record.event);
    }
    changes.sort_by_key(|change| change.topic_version);
    changes
}

type VerifiedSource = (
    PremiseHit,
    Option<EpistemicState>,
    Option<EpistemicState>,
    bool,
    PremiseSourceKind,
);

fn material_change(
    graph: &PremiseGraph,
    explanation: Explanation,
    audiences: &BTreeMap<Uuid, MaterialAudience>,
    material_id: Uuid,
    source: PremiseSourceKind,
) -> Option<VerifiedSource> {
    if audiences.get(&material_id) != Some(&MaterialAudience::TopicMembers) {
        return None;
    }
    Some((
        explanation.material_hit(graph, material_id)?,
        None,
        None,
        false,
        source,
    ))
}

/// The topic's recording of a claim; claims keep their body for good.
fn claim_body(snapshot: &WorkbenchSnapshot, claim_id: Uuid) -> Option<&ContentRef> {
    let topic = snapshot.access.facts.topic_id;
    snapshot
        .events
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::ClaimRecorded(event)
                if record.header.stream_id == claim_id
                    && event.claim_id == claim_id
                    && event.topic_id == topic =>
            {
                Some(&event.body)
            }
            _ => None,
        })
}

/// The excerpt of a claim of this topic. A verified premise, path or linked
/// claim always has a recording and a body, so a missing one is a storage
/// fault, never a reason to drop the claim.
async fn claim_excerpt(
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    claim_id: Uuid,
) -> Result<String, WorkbenchError> {
    let body = claim_body(snapshot, claim_id).ok_or(WorkbenchError::Unavailable)?;
    let body = content
        .get(body)
        .await?
        .ok_or(WorkbenchError::Unavailable)?;
    Ok(excerpt(&body))
}

/// A change's sentence and whether the viewer may see its chain beyond the premise.
struct Described {
    text: String,
    chain_visible: bool,
}

async fn describe(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    change: &RecordedPremiseChange,
) -> Result<Option<Described>, WorkbenchError> {
    if !snapshot.access.facts.members.contains(&viewer) {
        return Ok(None);
    }
    let premise_id = change.hit.premise;
    let &changed_id = change.hit.path.last().ok_or(WorkbenchError::Unavailable)?;
    let premise = claim_excerpt(snapshot, content, premise_id).await?;
    let changed = if changed_id == premise_id {
        None
    } else {
        Some(claim_excerpt(snapshot, content, changed_id).await?)
    };
    let t = change.topic_version;
    if change.source == PremiseSourceKind::Review {
        let (Some(previous), Some(state)) = (change.previous_state, change.state) else {
            return Err(WorkbenchError::Unavailable);
        };
        let subject = match &changed {
            None => format!("decision premise “{premise}”"),
            Some(changed) => {
                format!("“{changed}”, on which decision premise “{premise}” depends,")
            }
        };
        let text = if previous != state {
            let mut text = format!(
                "Premise changed — review needed: {subject} changed from {} to {} at Topic v{t}.",
                state_label(previous),
                state_label(state)
            );
            if change.corrected {
                text.push_str(" It was corrected after an objection.");
            }
            text
        } else if change.corrected {
            format!(
                "Premise changed — review needed: {subject} was corrected after an objection at Topic v{t}."
            )
        } else {
            format!("Premise changed — review needed: the condition of {subject} changed at Topic v{t}.")
        };
        return Ok(Some(Described {
            text,
            chain_visible: true,
        }));
    }
    let hidden = Described {
        text: format!(
            "Premise changed — review needed: a source cited in the chain of decision premise “{premise}” changed at Topic v{t}."
        ),
        chain_visible: false,
    };
    let Some(material_id) = change.hit.material else {
        return Ok(Some(hidden));
    };
    let topic = snapshot.access.facts.topic_id;
    let registration = snapshot
        .events
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::MaterialRegistered(event)
                if record.header.stream_id == material_id
                    && event.material_id == material_id
                    && event.topic_id == topic =>
            {
                Some(event)
            }
            _ => None,
        });
    // A material whose deletion was requested is not named (its title is being
    // removed): the change reads as a change of a source nobody can see.
    let Some(registration) = registration.filter(|registration| {
        AccessService::<dyn AccessReadPort>::material_visible(viewer, snapshot, registration)
            && !super::sharing::deletion_requested(snapshot, material_id)
    }) else {
        return Ok(Some(hidden));
    };
    let title = content
        .get(&registration.title)
        .await?
        .ok_or(WorkbenchError::Unavailable)?;
    let action = match change.source {
        PremiseSourceKind::MaterialRevised { version } => {
            format!("changed from v{} to v{version}", version.saturating_sub(1))
        }
        PremiseSourceKind::MaterialWithdrawn => "was withdrawn".into(),
        PremiseSourceKind::MaterialAccessLost => "has an unavailable original location".into(),
        PremiseSourceKind::Review => return Err(WorkbenchError::Unavailable),
    };
    let cited_by = match &changed {
        None => format!("decision premise “{premise}”"),
        Some(changed) => format!("“{changed}”, on which decision premise “{premise}” depends"),
    };
    Ok(Some(Described {
        text: format!(
            "Premise changed — review needed: “{title}” {action} at Topic v{t}; it is cited by {cited_by}."
        ),
        chain_visible: true,
    }))
}

/// The sentence of one verified premise change for `viewer`; `None` when the
/// viewer is not a current member. Claims are shown to every member as
/// excerpts; a material title only when the viewer can see the material.
pub async fn change_text(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    change: &RecordedPremiseChange,
) -> Result<Option<String>, WorkbenchError> {
    Ok(describe(viewer, snapshot, content, change)
        .await?
        .map(|described| described.text))
}

/// The wire form of verified premise changes for `viewer`, in the given
/// order; empty for a non-member. The path is only the premise when the
/// viewer cannot see the changed source.
pub async fn changes_wire(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    changes: &[RecordedPremiseChange],
) -> Result<Vec<PremiseChangeWire>, WorkbenchError> {
    let mut wires = Vec::with_capacity(changes.len());
    for change in changes {
        let Some(described) = describe(viewer, snapshot, content, change).await? else {
            continue;
        };
        let shown = if described.chain_visible {
            change.hit.path.as_slice()
        } else {
            std::slice::from_ref(&change.hit.premise)
        };
        let mut path = Vec::with_capacity(shown.len());
        for &claim_id in shown {
            path.push(claim_excerpt(snapshot, content, claim_id).await?);
        }
        wires.push(PremiseChangeWire {
            topic_version: change.topic_version,
            premise_claim_id: change.hit.premise,
            text: described.text,
            path,
        });
    }
    Ok(wires)
}

/// Linked premises with each claim's current state and condition, in the
/// given order. Every linked premise is a claim of this topic, so a missing
/// recording, body or condition is `Unavailable`.
pub async fn premises_wire(
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    ids: &[Uuid],
) -> Result<Vec<DecisionPremiseWire>, WorkbenchError> {
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let topic = snapshot.access.facts.topic_id;
    let wanted: BTreeSet<Uuid> = ids.iter().copied().collect();
    let mut current: BTreeMap<Uuid, (&ContentRef, EpistemicState, Option<&ContentRef>)> =
        BTreeMap::new();
    for record in &snapshot.events {
        if !wanted.contains(&record.header.stream_id) {
            continue;
        }
        match &record.event {
            DomainEvent::ClaimRecorded(event)
                if event.claim_id == record.header.stream_id && event.topic_id == topic =>
            {
                current.insert(
                    event.claim_id,
                    (&event.body, event.state, event.condition.as_ref()),
                );
            }
            DomainEvent::ClaimReviewed(event)
                if event.claim_id == record.header.stream_id && event.topic_id == topic =>
            {
                if let Some(claim) = current.get_mut(&event.claim_id) {
                    claim.1 = event.state;
                    // A review that states no condition keeps the earlier one.
                    if let Some(condition) = &event.condition {
                        claim.2 = Some(condition);
                    }
                }
            }
            _ => {}
        }
    }
    let mut premises = Vec::with_capacity(ids.len());
    for claim_id in ids {
        let &(body, state, condition) = current.get(claim_id).ok_or(WorkbenchError::Unavailable)?;
        let body = content
            .get(body)
            .await?
            .ok_or(WorkbenchError::Unavailable)?;
        let condition = match condition {
            Some(condition) => Some(
                content
                    .get(condition)
                    .await?
                    .ok_or(WorkbenchError::Unavailable)?,
            ),
            None => None,
        };
        premises.push(DecisionPremiseWire {
            claim_id: *claim_id,
            claim: excerpt(&body),
            state: state_label(state).into(),
            condition,
        });
    }
    Ok(premises)
}
