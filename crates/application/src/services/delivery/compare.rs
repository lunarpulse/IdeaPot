// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Delivered version against the current topic (S-10): what the recorded
//! facts of the topic say changed since an export that has a recorded
//! delivery. Derived on every read from the one snapshot the caller holds and
//! never stored (AD-5): the baseline is the export's recorded items, versions,
//! recorded inputs and its ledger position, never its `bundle_sha256` (which
//! identifies bytes and moves with every topic version).
//!
//! The comparison covers a closed list of recorded changes and says so on the
//! screen; it never guesses a change outside it. It has two steps. The
//! structural step ([`structure`], [`delivered_changes`]) is the same for
//! every member and holds numbers only: a draft cause is a numbers-only
//! [`PartCauseKind`] and only a cause every current member can see counts, so
//! no row depends on who reads. The wording step (`render`) writes the fixed
//! sentences; a later attention story calls the first step as it is. Rows
//! carry numbers and handles only; never a material title, a withdrawal
//! reason, a claim excerpt, a bundle text, a member or an event id.
use super::items::Context;
use super::records::item_label;
use crate::services::artifact_generated::{
    cause_sentence, derive, section_heading, DraftImpact, DraftKey, DraftStanding, GeneratedInputs,
};
use crate::services::concept::impact::ConceptImpact;
use crate::services::context_reason;
use crate::services::impact::CachedContent;
use crate::services::official::CurrentOfficial;
use crate::services::premise;
use crate::services::reconsideration::{fold_reconsiderations, OfficialAgreementState};
use crate::services::workbench::WorkbenchError;
use crate::{
    AccessReadPort, AccessService, ContentStorePort, DraftSection, GeneratedArtifactKind,
    GeneratedArtifactState, PartCauseKind, Uuid, WorkbenchSnapshot,
};
use ideapot_domain::agreement::reconsideration::ReconsiderationEvent;
use ideapot_domain::concept::{ConceptEvent, ConceptSource, ConceptState};
use ideapot_domain::delivery::{DeliveryState, ExportRecord, ExportedItem};
use ideapot_domain::sharing::SharedItem;
use ideapot_domain::DomainEvent;
use ideapot_wire::{HandoffChangeWire, HandoffComparisonWire};
use std::collections::{BTreeMap, BTreeSet};

/// One recorded change since delivery, by numbers only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Change {
    OfficialReplaced {
        from: u64,
        to: u64,
    },
    OfficialReconsidered {
        version: u64,
    },
    OfficialNotCurrent {
        version: u64,
    },
    DraftFollowed {
        kind: GeneratedArtifactKind,
        from: u64,
        to: u64,
    },
    DraftMarked {
        kind: GeneratedArtifactKind,
        version: u64,
    },
    /// A recorded cause every member can see reached the draft, as numbers.
    DraftNeedsReview {
        kind: GeneratedArtifactKind,
        version: u64,
        cause: PartCauseKind,
        part: Option<DraftSection>,
    },
    DraftUnreadable {
        kind: GeneratedArtifactKind,
        version: u64,
    },
    MeaningCorrected {
        concept: u64,
        meaning: u64,
        from: u64,
        to: u64,
    },
    MeaningAdded {
        concept: u64,
        meaning: u64,
    },
    RelationCorrected {
        relation: u64,
        from: u64,
        to: u64,
    },
    RelationRetracted {
        relation: u64,
    },
    /// Recorded inputs of the item that were withdrawn, lost to the members
    /// or can no longer be read: how many distinct sources.
    SourcesLost {
        count: u64,
    },
}

/// A change and the carried item it is about. `at` is the ledger position
/// of the event that made the change: the recorded change itself, the event
/// that lost a source, the reconsideration's opening, or, where no event
/// belongs to it, the export's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct ItemChange {
    pub item: ExportedItem,
    pub change: Change,
    pub at: usize,
}

/// The structural comparison of one delivered export.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct DeliveredComparison {
    pub changes: Vec<ItemChange>,
}

impl DeliveredComparison {
    /// The label of each carried item that changed, in the comparison's
    /// order, once each. The same for every member.
    pub(crate) fn changed_items(&self) -> Vec<String> {
        let mut labels: Vec<String> = Vec::new();
        for entry in &self.changes {
            let label = item_label(&entry.item);
            if !labels.contains(&label) {
                labels.push(label);
            }
        }
        labels
    }

    /// The ledger position of the latest change: the event whose identity
    /// and time date the whole comparison.
    pub(crate) fn latest_change(&self) -> Option<usize> {
        self.changes.iter().map(|entry| entry.at).max()
    }
}

/// Everything the structural comparison reads, resolved on one snapshot.
pub(crate) struct CompareFacts<'a> {
    /// The ledger position of every event of the snapshot.
    pub positions: &'a BTreeMap<Uuid, usize>,
    pub current: Option<&'a CurrentOfficial>,
    pub generated: &'a GeneratedArtifactState,
    /// The recorded impacts on drafts every member can see, in ledger order.
    pub impacts: &'a [DraftImpact],
    pub concepts: &'a ConceptState,
    /// The drafts whose standing is now `SourceUnavailable`.
    pub unreadable: &'a BTreeSet<DraftKey>,
    /// Per export and item index (in the export's item order), how many
    /// distinct recorded sources were lost and the ledger position of the
    /// latest event that lost one.
    pub lost: &'a BTreeMap<(u64, usize), (u64, usize)>,
    /// The ledger position of each reconsideration's opening, by number.
    pub opened: &'a BTreeMap<u64, usize>,
}

/// Where a standing (not a recorded event) sorts: after every recorded change
/// of its item, in the order of the closed list.
const NOW: usize = usize::MAX;

fn position(facts: &CompareFacts<'_>, event_id: Uuid) -> Result<usize, WorkbenchError> {
    facts
        .positions
        .get(&event_id)
        .copied()
        .ok_or(WorkbenchError::Unavailable)
}

/// The recorded changes since `record`'s export, in the fixed order: the
/// official record, the drafts (carried order), the concepts, the relations,
/// then the lost sources of each item; within one item by the ledger position
/// of the change (a standing sorts last). Only changes recorded after the
/// export's own ledger position count. A stored fact the snapshot does not
/// hold is a storage fault (`Unavailable`), never an absent change.
fn compare(
    record: &ExportRecord,
    facts: &CompareFacts<'_>,
) -> Result<DeliveredComparison, WorkbenchError> {
    let exported = &record.exported;
    let export_position = position(facts, record.event_id)?;
    let mut changes = Vec::new();
    for (index, item) in exported.items.iter().enumerate() {
        let mut item_changes: Vec<(usize, Change)> = Vec::new();
        // Where a standing change is dated: the event that made it.
        let mut standing_at = export_position;
        match item {
            ExportedItem::OfficialRecord {
                official_version,
                official_event_id,
            } => {
                let version = *official_version;
                match facts.current {
                    None => item_changes.push((NOW, Change::OfficialNotCurrent { version })),
                    Some(current) => {
                        let now = current.record.official_version;
                        let at = position(facts, current.event_id)?;
                        if now > version {
                            item_changes.push((
                                at,
                                Change::OfficialReplaced {
                                    from: version,
                                    to: now,
                                },
                            ));
                        } else if now < version || current.event_id != *official_event_id {
                            standing_at = at;
                            item_changes.push((NOW, Change::OfficialNotCurrent { version }));
                        } else if let OfficialAgreementState::UnderReconsideration {
                            reconsideration,
                            since_topic_version,
                        } = current.agreement
                        {
                            // A reconsideration already open when the bundle
                            // was judged is not a change since.
                            if since_topic_version > exported.topic_version {
                                standing_at = facts
                                    .opened
                                    .get(&reconsideration)
                                    .copied()
                                    .ok_or(WorkbenchError::Unavailable)?;
                                item_changes.push((NOW, Change::OfficialReconsidered { version }));
                            }
                        }
                    }
                }
            }
            ExportedItem::ArtifactDraft { kind, version, .. } => {
                let key: DraftKey = (*kind, *version);
                if let Some(latest) = facts.generated.latest(*kind) {
                    if latest.generated.version > *version {
                        item_changes.push((
                            position(facts, latest.event_id)?,
                            Change::DraftFollowed {
                                kind: *kind,
                                from: *version,
                                to: latest.generated.version,
                            },
                        ));
                    }
                }
                if let Some(mark) = facts.generated.mark_of(*kind, *version) {
                    let at = position(facts, mark.event_id)?;
                    if at > export_position {
                        item_changes.push((
                            at,
                            Change::DraftMarked {
                                kind: *kind,
                                version: *version,
                            },
                        ));
                    }
                }
                for impact in facts.impacts {
                    if impact.key() == key && impact.position() > export_position {
                        item_changes.push((
                            impact.position(),
                            Change::DraftNeedsReview {
                                kind: *kind,
                                version: *version,
                                cause: impact.kind,
                                part: impact.part,
                            },
                        ));
                    }
                }
                if facts.unreadable.contains(&key) {
                    // A source lost after the export: its place is the
                    // standing, after the recorded changes; its date is the
                    // event that lost it.
                    standing_at = facts
                        .lost
                        .get(&(exported.export, index))
                        .map_or(export_position, |(_, at)| *at);
                    item_changes.push((
                        NOW,
                        Change::DraftUnreadable {
                            kind: *kind,
                            version: *version,
                        },
                    ));
                }
            }
            ExportedItem::Concept { concept, meanings } => {
                let state = facts
                    .concepts
                    .concept(*concept)
                    .ok_or(WorkbenchError::Unavailable)?;
                for carried in meanings {
                    let found = facts
                        .concepts
                        .meaning(*concept, carried.meaning)
                        .ok_or(WorkbenchError::Unavailable)?;
                    if found.current.version > carried.version {
                        item_changes.push((
                            position(facts, found.current.event_id)?,
                            Change::MeaningCorrected {
                                concept: *concept,
                                meaning: carried.meaning,
                                from: carried.version,
                                to: found.current.version,
                            },
                        ));
                    }
                }
                for found in &state.meanings {
                    if !meanings
                        .iter()
                        .any(|carried| carried.meaning == found.meaning)
                    {
                        let first = found.earlier.first().unwrap_or(&found.current);
                        item_changes.push((
                            position(facts, first.event_id)?,
                            Change::MeaningAdded {
                                concept: *concept,
                                meaning: found.meaning,
                            },
                        ));
                    }
                }
            }
            ExportedItem::Relation { relation, version } => {
                let found = facts
                    .concepts
                    .relation(*relation)
                    .ok_or(WorkbenchError::Unavailable)?;
                if found.current.version > *version {
                    item_changes.push((
                        position(facts, found.current.event_id)?,
                        Change::RelationCorrected {
                            relation: *relation,
                            from: *version,
                            to: found.current.version,
                        },
                    ));
                }
                if let Some(retraction) = &found.retracted {
                    item_changes.push((
                        position(facts, retraction.event_id)?,
                        Change::RelationRetracted {
                            relation: *relation,
                        },
                    ));
                }
            }
        }
        item_changes.sort_by_key(|(at, _)| *at);
        changes.extend(item_changes.into_iter().map(|(sort, change)| ItemChange {
            item: item.clone(),
            change,
            at: if sort == NOW { standing_at } else { sort },
        }));
    }
    for (index, item) in exported.items.iter().enumerate() {
        if let Some((count, at)) = facts
            .lost
            .get(&(exported.export, index))
            .filter(|(count, _)| *count > 0)
        {
            changes.push(ItemChange {
                item: item.clone(),
                change: Change::SourcesLost { count: *count },
                at: *at,
            });
        }
    }
    Ok(DeliveredComparison { changes })
}

/// The structural comparison of each export in `exports` that has a recorded
/// delivery; an export without one is not compared.
pub(crate) fn delivered_changes(
    state: &DeliveryState,
    exports: &[u64],
    facts: &CompareFacts<'_>,
) -> Result<BTreeMap<u64, DeliveredComparison>, WorkbenchError> {
    let mut compared = BTreeMap::new();
    for export in exports {
        let Some(record) = state
            .export(*export)
            .filter(|record| record.delivery.is_some())
        else {
            continue;
        };
        compared.insert(*export, compare(record, facts)?);
    }
    Ok(compared)
}

fn label(kind: GeneratedArtifactKind) -> &'static str {
    GeneratedInputs::kind_label(kind)
}

/// The sentences of one comparison. Fixed wording over numbers: the cause of
/// a draft is the 7.2 numbers-only sentence, never a title, a reason or an
/// excerpt, so every member reads the same rows.
pub(crate) fn render(comparison: &DeliveredComparison) -> HandoffComparisonWire {
    let mut changes = Vec::with_capacity(comparison.changes.len());
    let mut withdrawn_sources = false;
    for entry in &comparison.changes {
        let mut part = None;
        let text = match &entry.change {
            Change::OfficialReplaced { from, to } => {
                format!("Official record v{from} was replaced by official record v{to}.")
            }
            Change::OfficialReconsidered { version } => {
                format!("Official record v{version} is under reconsideration.")
            }
            Change::OfficialNotCurrent { version } => {
                format!("Official record v{version} is no longer current.")
            }
            Change::DraftFollowed { kind, from, to } => {
                format!(
                    "{} draft v{from} was followed by draft v{to}.",
                    label(*kind)
                )
            }
            Change::DraftMarked { kind, version } => format!(
                "{} draft v{version} was marked as an official-marked artifact after delivery.",
                label(*kind)
            ),
            Change::DraftNeedsReview {
                kind,
                version,
                cause,
                part: section,
            } => {
                part = Some(section.map_or_else(
                    || "undetermined".to_owned(),
                    |s| section_heading(s).to_owned(),
                ));
                format!(
                    "{} draft v{version} needs review: {}",
                    label(*kind),
                    cause_sentence(*cause)
                )
            }
            Change::DraftUnreadable { kind, version } => {
                format!(
                    "{} draft v{version} can no longer be read here.",
                    label(*kind)
                )
            }
            Change::MeaningCorrected {
                concept,
                meaning,
                from,
                to,
            } => {
                format!("Concept {concept} meaning {meaning} was corrected from v{from} to v{to}.")
            }
            Change::MeaningAdded { concept, meaning } => {
                format!("Concept {concept} has a new meaning {meaning}.")
            }
            Change::RelationCorrected { relation, from, to } => {
                format!("Relation {relation} was corrected from v{from} to v{to}.")
            }
            Change::RelationRetracted { relation } => {
                format!("Relation {relation} was retracted.")
            }
            Change::SourcesLost { count } => {
                withdrawn_sources = true;
                format!(
                    "Sources used by {} were withdrawn or can no longer be read here: {count}.",
                    item_label(&entry.item)
                )
            }
        };
        changes.push(HandoffChangeWire {
            item_title: item_label(&entry.item),
            text,
            part,
        });
    }
    HandoffComparisonWire {
        changes,
        withdrawn_sources,
        unavailable: false,
    }
}

/// A comparison that could not be assessed: never "no change".
fn unassessed() -> HandoffComparisonWire {
    HandoffComparisonWire {
        changes: Vec::new(),
        withdrawn_sources: false,
        unavailable: true,
    }
}

/// Where a recorded input's event lives: the part of the topic that owns the
/// input's text.
enum Owner {
    /// The topic's own title and purpose, a draft: never counted as a source
    /// of the item they are an input of.
    Other,

    Concept(u64),
    Relation(u64),
    /// A claim, a material, an objection, a decision or an invariant: the
    /// official content's inputs.
    Official,
}

fn owner_of(event: &DomainEvent) -> Owner {
    match event {
        DomainEvent::TopicOpened(_)
        | DomainEvent::TopicPurposeRevised(_)
        | DomainEvent::TopicProfileRevised(_)
        | DomainEvent::GeneratedArtifact(_) => Owner::Other,
        DomainEvent::Concept(ConceptEvent::ConceptCreated(event)) => Owner::Concept(event.concept),
        DomainEvent::Concept(ConceptEvent::MeaningAdded(event)) => Owner::Concept(event.concept),
        DomainEvent::Concept(ConceptEvent::MeaningCorrected(event)) => {
            Owner::Concept(event.concept)
        }
        DomainEvent::Concept(ConceptEvent::RelationRecorded(event)) => {
            Owner::Relation(event.relation)
        }
        DomainEvent::Concept(ConceptEvent::RelationCorrected(event)) => {
            Owner::Relation(event.relation)
        }
        _ => Owner::Official,
    }
}

/// The material an event registers or revises.
fn material_of(event: &DomainEvent) -> Option<Uuid> {
    match event {
        DomainEvent::MaterialRegistered(event) => Some(event.material_id),
        DomainEvent::MaterialRevised(event) => Some(event.material_id),
        _ => None,
    }
}

/// The material a material, sharing, withdrawal or access event is about.
fn material_event(event: &DomainEvent) -> Option<Uuid> {
    match event {
        DomainEvent::MaterialRegistered(event) => Some(event.material_id),
        DomainEvent::MaterialRevised(event) => Some(event.material_id),
        DomainEvent::MaterialWithdrawn(event) => Some(event.material_id),
        DomainEvent::MaterialDeletionRequested(event) => Some(event.material_id),
        DomainEvent::MaterialAccessLost(event) => Some(event.material_id),
        DomainEvent::MaterialAccessRestored(event) => Some(event.material_id),
        DomainEvent::ItemShared(event) => match event.item {
            SharedItem::Material { material_id } => Some(material_id),
            _ => None,
        },
        _ => None,
    }
}

/// Whether a cited material is lost to the members: withdrawn, access-lost,
/// unconfirmed, of another topic or no longer shared with every member.
fn material_lost(context: &Context<'_>, material_id: Uuid) -> Result<bool, WorkbenchError> {
    let snapshot = context.snapshot;
    let refs = context
        .fold
        .materials
        .get(&material_id)
        .ok_or(WorkbenchError::Unavailable)?;
    Ok(refs.excluded()
        || refs.registration.topic_id != snapshot.access.facts.topic_id
        || !AccessService::<dyn AccessReadPort>::material_common_visible(
            snapshot,
            &refs.registration,
            false,
        ))
}

/// The materials the sources of a concept or relation version cite.
fn cited(sources: &[ConceptSource]) -> impl Iterator<Item = Uuid> + '_ {
    sources.iter().filter_map(|source| match source {
        ConceptSource::Material { material_id, .. } => Some(*material_id),
        ConceptSource::ClientStatement { .. } => None,
    })
}

/// How many distinct recorded sources of each item of the displayed exports
/// were lost since: a material that is withdrawn, access-lost, no longer
/// shared with every member or unconfirmed, or a recorded text the store no
/// longer holds. A concept or relation counts the materials its carried
/// versions cite (a shared material's title is carried under the meaning's or
/// relation's own event, not the material's). Each source counts once per
/// item; the same lost source counts for each item that used it.
async fn lost_sources(
    context: &Context<'_>,
    cache: &CachedContent<'_>,
    state: &DeliveryState,
    exports: &[u64],
) -> Result<BTreeMap<(u64, usize), (u64, usize)>, WorkbenchError> {
    let snapshot = context.snapshot;
    let events: BTreeMap<Uuid, &DomainEvent> = snapshot
        .events
        .iter()
        .map(|recorded| (recorded.header.event_id, &recorded.event))
        .collect();
    // The latest ledger position of an event about each material (its
    // registration, a revision, a withdrawal, an access loss or a share): the event that most recently lost it, or else an earlier one.
    let mut material_at: BTreeMap<Uuid, usize> = BTreeMap::new();
    let mut event_at: BTreeMap<Uuid, usize> = BTreeMap::new();
    for (position, recorded) in snapshot.events.iter().enumerate() {
        event_at.insert(recorded.header.event_id, position);
        if let Some(material) = material_event(&recorded.event) {
            material_at.insert(material, position);
        }
    }
    let mut lost = BTreeMap::new();
    for export in exports {
        let Some(record) = state
            .export(*export)
            .filter(|record| record.delivery.is_some())
        else {
            continue;
        };
        let export_position = event_at
            .get(&record.event_id)
            .copied()
            .ok_or(WorkbenchError::Unavailable)?;
        // A lost source is dated by the latest event about it after the
        // export; when none is later (a text the store no longer holds), by
        // the export.
        let lost_at = |(is_material, id): (bool, Uuid)| {
            if is_material {
                material_at
                    .get(&id)
                    .copied()
                    .unwrap_or(0)
                    .max(export_position)
            } else {
                export_position
            }
        };
        let inputs = &record.exported.inputs;
        // Per input: the source it is a text of when it is lost.
        let mut gone: Vec<Option<(bool, Uuid)>> = Vec::with_capacity(inputs.len());
        let mut owners = Vec::with_capacity(inputs.len());
        for input in inputs {
            let event = events
                .get(&input.event_id)
                .copied()
                .ok_or(WorkbenchError::Unavailable)?;
            owners.push(owner_of(event));
            let material = material_of(event);
            let withdrawn = match material {
                Some(material_id) => material_lost(context, material_id)?,
                None => false,
            };
            let unreadable = match &input.content {
                Some(reference) => cache.get(reference).await?.is_none(),
                None => false,
            };
            gone.push(
                (withdrawn || unreadable)
                    .then(|| material.map_or((false, input.event_id), |id| (true, id))),
            );
        }
        for (index, item) in record.exported.items.iter().enumerate() {
            let draft_inputs: BTreeSet<_> = match item {
                ExportedItem::ArtifactDraft { kind, version, .. } => {
                    let draft = context
                        .inputs
                        .generated()
                        .draft(*kind, *version)
                        .ok_or(WorkbenchError::Unavailable)?;
                    GeneratedInputs::draft_inputs(draft)
                        .into_iter()
                        .map(|input| input.sort_key())
                        .collect()
                }
                _ => BTreeSet::new(),
            };
            let mut sources: BTreeSet<(bool, Uuid)> = inputs
                .iter()
                .enumerate()
                .filter(|(at, input)| match (item, &owners[*at]) {
                    (ExportedItem::OfficialRecord { .. }, Owner::Official) => true,
                    (ExportedItem::ArtifactDraft { .. }, _) => {
                        draft_inputs.contains(&input.sort_key())
                    }
                    (ExportedItem::Concept { concept, .. }, Owner::Concept(owner)) => {
                        concept == owner
                    }
                    (ExportedItem::Relation { relation, .. }, Owner::Relation(owner)) => {
                        relation == owner
                    }
                    _ => false,
                })
                .filter_map(|(at, _)| gone[at])
                .collect();
            // The sources the carried versions list.
            let listed: Vec<Uuid> = match item {
                ExportedItem::Concept { concept, meanings } => {
                    let mut ids = Vec::new();
                    for carried in meanings {
                        let meaning = context
                            .concepts
                            .meaning(*concept, carried.meaning)
                            .ok_or(WorkbenchError::Unavailable)?;
                        let version = meaning
                            .versions()
                            .find(|version| version.version == carried.version)
                            .ok_or(WorkbenchError::Unavailable)?;
                        ids.extend(cited(&version.sources));
                    }
                    ids
                }
                ExportedItem::Relation { relation, version } => {
                    let found = context
                        .concepts
                        .relation(*relation)
                        .ok_or(WorkbenchError::Unavailable)?;
                    let carried = found
                        .versions()
                        .find(|candidate| candidate.version == *version)
                        .ok_or(WorkbenchError::Unavailable)?;
                    cited(&carried.sources).collect()
                }
                _ => Vec::new(),
            };
            for material_id in listed {
                if material_lost(context, material_id)? {
                    sources.insert((true, material_id));
                }
            }
            if !sources.is_empty() {
                let at = sources
                    .iter()
                    .copied()
                    .map(lost_at)
                    .max()
                    .unwrap_or(export_position);
                lost.insert((record.exported.export, index), (sources.len() as u64, at));
            }
        }
    }
    Ok(lost)
}

/// The impacts on drafts every current member can see: a cause counts only
/// when it is valid for every member (a Registrant's or an Only-me material,
/// or a claim only some members may read, is a cause for nobody here), so the
/// rows never depend on who reads. Numbers only.
pub(crate) fn common_impacts(
    snapshot: &WorkbenchSnapshot,
    generated: &GeneratedArtifactState,
    drafts: &BTreeSet<DraftKey>,
) -> Result<Vec<DraftImpact>, WorkbenchError> {
    crate::testkit::inspection::count_common_impact_pass();
    let (_, reconsiderations) = fold_reconsiderations(snapshot)?;
    let premises = premise::recorded_changes(snapshot);
    let concept = ConceptImpact::of(snapshot)?;
    type Key = (DraftKey, Option<DraftSection>, Uuid);
    let key_of = |impact: &DraftImpact| -> Key { (impact.key(), impact.part, impact.event_id) };
    let mut common: Option<(Vec<DraftImpact>, BTreeSet<Key>)> = None;
    for member in &snapshot.access.facts.members {
        let causes = context_reason::causes_since(*member, snapshot, &premises, 0, None);
        let impacts: Vec<DraftImpact> =
            derive(snapshot, generated, &reconsiderations, &causes, &concept)
                .into_iter()
                .filter(|impact| drafts.contains(&impact.key()))
                .collect();
        let keys: BTreeSet<Key> = impacts.iter().map(key_of).collect();
        common = Some(match common {
            None => (impacts, keys),
            Some((kept, shared)) => {
                let both: BTreeSet<Key> = shared.intersection(&keys).copied().collect();
                (kept, both)
            }
        });
    }
    Ok(common
        .map(|(impacts, shared)| {
            impacts
                .into_iter()
                .filter(|impact| shared.contains(&key_of(impact)))
                .collect()
        })
        .unwrap_or_default())
}

/// The viewer-independent structural comparison of each of `exports` that has
/// a recorded delivery, from the snapshot and folds `context` holds. This is
/// the entry point a later attention story calls.
pub(crate) async fn structure(
    context: &Context<'_>,
    cache: &CachedContent<'_>,
    state: &DeliveryState,
    delivered: &[u64],
) -> Result<BTreeMap<u64, DeliveredComparison>, WorkbenchError> {
    let drafts = exported_drafts(state, delivered);
    let impacts = if drafts.is_empty() {
        Vec::new()
    } else {
        common_impacts(context.snapshot, context.inputs.generated(), &drafts)?
    };
    structure_with(context, cache, state, delivered, &impacts).await
}

/// The drafts the `delivered` exports carried.
pub(crate) fn exported_drafts(state: &DeliveryState, delivered: &[u64]) -> BTreeSet<DraftKey> {
    delivered
        .iter()
        .filter_map(|export| state.export(*export))
        .flat_map(|record| record.exported.items.iter())
        .filter_map(|item| match item {
            ExportedItem::ArtifactDraft { kind, version, .. } => Some((*kind, *version)),
            _ => None,
        })
        .collect()
}

/// [`structure`] over impacts the caller already derived with
/// [`common_impacts`] (a superset of the exported drafts' is fine: only an
/// export's own drafts' count). One derivation can serve a caller that needs
/// the same impacts for more than the comparison.
pub(crate) async fn structure_with(
    context: &Context<'_>,
    cache: &CachedContent<'_>,
    state: &DeliveryState,
    delivered: &[u64],
    impacts: &[DraftImpact],
) -> Result<BTreeMap<u64, DeliveredComparison>, WorkbenchError> {
    let snapshot = context.snapshot;
    let mut positions: BTreeMap<Uuid, usize> = BTreeMap::new();
    let mut opened: BTreeMap<u64, usize> = BTreeMap::new();
    for (position, recorded) in snapshot.events.iter().enumerate() {
        positions.insert(recorded.header.event_id, position);
        if let DomainEvent::Reconsideration(ReconsiderationEvent::ReconsiderationOpened(event)) =
            &recorded.event
        {
            opened.insert(event.reconsideration, position);
        }
    }
    let generated = context.inputs.generated();
    let mut unreadable = BTreeSet::new();
    for key in &exported_drafts(state, delivered) {
        let record = generated
            .draft(key.0, key.1)
            .ok_or(WorkbenchError::Unavailable)?;
        if matches!(
            context.inputs.standing(cache, record).await?,
            DraftStanding::Unavailable
        ) {
            unreadable.insert(*key);
        }
    }
    let lost = lost_sources(context, cache, state, delivered).await?;
    let facts = CompareFacts {
        positions: &positions,
        current: context.inputs.current(),
        generated,
        impacts,
        concepts: &context.concepts,
        unreadable: &unreadable,
        lost: &lost,
        opened: &opened,
    };
    delivered_changes(state, delivered, &facts)
}

/// The rendered comparison of each of `exports` that has a recorded
/// delivery. Any failure to assess leaves every such export `unavailable`: it
/// is never "no change".
pub(super) async fn comparisons(
    context: &Context<'_>,
    cache: &CachedContent<'_>,
    state: &DeliveryState,
    exports: &[u64],
) -> BTreeMap<u64, HandoffComparisonWire> {
    let delivered: Vec<u64> = exports
        .iter()
        .copied()
        .filter(|export| {
            state
                .export(*export)
                .is_some_and(|record| record.delivery.is_some())
        })
        .collect();
    if delivered.is_empty() {
        return BTreeMap::new();
    }
    match structure(context, cache, state, &delivered).await {
        Ok(compared) => compared
            .iter()
            .map(|(export, comparison)| (*export, render(comparison)))
            .collect(),
        Err(_) => delivered
            .into_iter()
            .map(|export| (export, unassessed()))
            .collect(),
    }
}
