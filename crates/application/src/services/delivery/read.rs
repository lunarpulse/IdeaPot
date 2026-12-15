// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::bundle::{assemble, encode, TopicHeader};
use super::items::{
    concept_title, draft_title, official_title, relation_title, Context, Evaluated, Part,
};
use super::records::records;
use super::redelivery::{check, rows as redelivery_rows, same_target};
use super::{fold_delivery, purpose, selections, target, Refusal, Selection};
use crate::services::artifact_generated::{DraftStanding, GeneratedInputs};
use crate::services::impact::CachedContent;
use crate::services::workbench::WorkbenchError;
use crate::{
    AccessReadPort, AccessService, ClockPort, ContentRef, ContentStorePort, LedgerPosition, Uuid,
    WorkbenchReadPort, WorkbenchSnapshot, GENERATED_ARTIFACT_KINDS,
};
use ideapot_domain::access::ExternalShareDecision;
use ideapot_domain::artifact::generated::GeneratedArtifactEvent;
use ideapot_domain::client_relay::client_relay_stream_id;
use ideapot_domain::concept::{concept_stream_id, ConceptEvent};
use ideapot_domain::delivery::{
    ExportInput, ExportedItem, HandoffExclusion, HandoffItemKey, LineageNeed, StaleKind,
};
use ideapot_domain::DomainEvent;
use ideapot_wire::{
    HandoffCandidateWire, HandoffCandidatesWire, HandoffExcludedWire, HandoffIncludedWire,
    HandoffItemWire, HandoffMeaningWire, HandoffPreviewRequestWire, HandoffPreviewWire,
    HandoffRedeliveryPreviewWire,
};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

const REVIEW_NEEDED_NOTE: &str = "Review needed";
const SOURCE_UNAVAILABLE_NOTE: &str = "Source unavailable";

/// The reason a row gives for leaving an item out. `title` names the item
/// itself only for the generic private wording; a private meaning source is
/// named by its own title through [`private_source_reason`].
fn reason(exclusion: HandoffExclusion, title: &str) -> String {
    match exclusion {
        HandoffExclusion::NotConfirmed => {
            "Not included: external sharing was not confirmed for this item.".into()
        }
        HandoffExclusion::Stale(StaleKind::ReviewNeeded) => {
            "Not included: review needed — its sources changed since it was generated.".into()
        }
        HandoffExclusion::Stale(StaleKind::ChangedSinceChosen) => {
            "Not included: it changed after you chose it. Check it and confirm again.".into()
        }
        HandoffExclusion::Unavailable => {
            "Not included: a source was withdrawn or can no longer be read.".into()
        }
        HandoffExclusion::LineageMissing(LineageNeed::OfficialRecord) => {
            "Not included: also select and confirm the official record it is based on.".into()
        }
        HandoffExclusion::LineageMissing(LineageNeed::BothConcepts) => {
            "Not included: also select and confirm both related concepts.".into()
        }
        HandoffExclusion::PrivateSource => private_source_reason(title),
    }
}

fn private_source_reason(title: &str) -> String {
    format!(
        "Not included: {title} is not shared with every member so it is never shared externally."
    )
}

/// A connector copy stays out whoever it is shared with in the topic, so the
/// reason never says it lacks a wider audience.
fn connector_source_reason(title: &str) -> String {
    format!(
        "Not included: {title} is a stored copy of online material, so it is never shared externally."
    )
}

/// The external handoff preview (S-10). See the module documentation.
pub struct HandoffService {
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    clock: Arc<dyn ClockPort>,
}

impl HandoffService {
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

    /// The one full snapshot of a request, for a current member only: a
    /// missing topic, a non-member and a removed member are all `NotFound`.
    async fn member_snapshot(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<WorkbenchSnapshot, WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot.access).allowed {
            return Err(WorkbenchError::NotFound);
        }
        Ok(snapshot)
    }

    /// The items `viewer` may choose: the current official record, the newest
    /// draft of each kind, every concept and every active relation whose whole
    /// recorded lineage every member can see. Judged from the full lineage, so
    /// the list and its counts are the same for every current member; an item
    /// resting on a source that is not written for every member is not
    /// offered, with no trace. One snapshot, one light access recheck; a topic
    /// that moved meanwhile is a `Conflict` and a viewer removed meanwhile
    /// `NotFound`.
    pub async fn candidates_reflected(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(HandoffCandidatesWire, LedgerPosition), WorkbenchError> {
        let snapshot = self.member_snapshot(viewer, topic_id).await?;
        let cache = CachedContent::new(self.content.as_ref());
        let context = Context::of(viewer, &snapshot, &cache)?;
        let index = context.index().await?;
        let mut items = Vec::new();
        if let (Some(current), false) = (context.inputs.current(), context.inputs.private_lineage())
        {
            let (premises, evidence, points) = context
                .inputs
                .official_counts()
                .ok_or(WorkbenchError::Unavailable)?;
            let version = current.record.official_version;
            items.push(HandoffCandidateWire {
                item: HandoffItemWire::OfficialRecord {
                    official_version: version,
                },
                title: official_title(version),
                lineage: format!(
                    "Lineage: {premises} premise claims, {evidence} evidence materials, {points} open points"
                ),
                note: None,
            });
            let generated = context.inputs.generated();
            for kind in GENERATED_ARTIFACT_KINDS {
                let Some(record) = generated
                    .latest(kind)
                    .filter(|record| !context.inputs.draft_private(record))
                else {
                    continue;
                };
                let draft = &record.generated;
                let note = match context.inputs.standing(&cache, record).await? {
                    DraftStanding::Current(_) => None,
                    DraftStanding::ReviewNeeded => Some(REVIEW_NEEDED_NOTE.to_owned()),
                    DraftStanding::Unavailable => Some(SOURCE_UNAVAILABLE_NOTE.to_owned()),
                };
                items.push(HandoffCandidateWire {
                    item: HandoffItemWire::ArtifactDraft {
                        artifact_kind: GeneratedInputs::kind_wire(kind),
                        version: draft.version,
                    },
                    title: draft_title(kind, draft.version),
                    lineage: format!(
                        "Lineage: official record v{}, {} recorded inputs",
                        draft.official_version,
                        GeneratedInputs::recorded_inputs(record)
                    ),
                    note,
                });
            }
        }
        for record in &context.concepts.concepts {
            let lineage = index
                .concepts
                .get(&record.concept)
                .ok_or(WorkbenchError::Unavailable)?;
            if lineage.private {
                continue;
            }
            let term = cache.get(&record.term).await?;
            let note = if term.is_none() || lineage.unavailable {
                Some(SOURCE_UNAVAILABLE_NOTE.to_owned())
            } else if lineage.moved {
                Some(REVIEW_NEEDED_NOTE.to_owned())
            } else {
                None
            };
            items.push(HandoffCandidateWire {
                item: HandoffItemWire::Concept {
                    concept: record.concept,
                    meanings: record
                        .meanings
                        .iter()
                        .map(|meaning| HandoffMeaningWire {
                            meaning: meaning.meaning,
                            version: meaning.current.version,
                        })
                        .collect(),
                },
                title: concept_title(record.concept, term.as_deref()),
                lineage: format!(
                    "Lineage: {} sources every member can see",
                    lineage.meanings.iter().map(Vec::len).sum::<usize>()
                ),
                note,
            });
        }
        for record in context
            .concepts
            .relations
            .iter()
            .filter(|record| record.is_active())
        {
            let current = &record.current;
            // Both ends must resolve: a stored relation that does not is a
            // storage fault in the candidate read too.
            context.end(&current.from)?;
            context.end(&current.to)?;
            let lineage = index
                .relations
                .get(&record.relation)
                .ok_or(WorkbenchError::Unavailable)?;
            if lineage.private {
                continue;
            }
            items.push(HandoffCandidateWire {
                item: HandoffItemWire::Relation {
                    relation: record.relation,
                    version: current.version,
                },
                title: relation_title(
                    record.relation,
                    &current.from,
                    current.relation_type,
                    &current.to,
                ),
                lineage: format!(
                    "Lineage: concepts {} and {}",
                    current.from.concept, current.to.concept
                ),
                note: if lineage.unavailable {
                    Some(SOURCE_UNAVAILABLE_NOTE.to_owned())
                } else if lineage.moved {
                    Some(REVIEW_NEEDED_NOTE.to_owned())
                } else {
                    None
                },
            });
        }
        let topic_version = snapshot.access.facts.version;
        let records = records(&context, &cache).await?;
        self.recheck(viewer, &snapshot).await?;
        Ok((
            HandoffCandidatesWire {
                schema_version: 1,
                topic_version,
                read_at_micros: self.clock.now_micros(),
                items,
                records: records.rows,
                records_total: records.total,
                records_unavailable: records.unavailable,
            },
            snapshot.access.authorization_position,
        ))
    }

    /// The one light access recheck before a read returns, after every text
    /// is read: a viewer removed meanwhile is `NotFound`, and anything
    /// recorded anywhere since the snapshot (the topic's version or the
    /// ledger position, which also moves with the concept, generated and
    /// official streams the judgement read) is a `Conflict`.
    async fn recheck(
        &self,
        viewer: Uuid,
        snapshot: &WorkbenchSnapshot,
    ) -> Result<(), WorkbenchError> {
        let recheck = AccessService::new(self.access.clone())
            .topic_access(viewer, snapshot.access.facts.topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !recheck.allowed {
            return Err(WorkbenchError::NotFound);
        }
        if recheck.topic_version != snapshot.access.facts.version
            || recheck.authorization_position != snapshot.access.authorization_position
        {
            return Err(WorkbenchError::Conflict);
        }
        Ok(())
    }

    /// Previews the bundle of the chosen and confirmed items. Order: the
    /// raw input checks, one full snapshot, the membership decision (a
    /// non-member, a missing topic and an unparseable one are the same `not
    /// found`), the one shared judgement ([`judge_handoff`]: each item's
    /// judgement and the bundle), one light access recheck. Nothing is
    /// written. A request that names an item resting on a source not written
    /// for every member is the same `Invalid` as one naming nothing. The
    /// bundle bytes and hash do not depend on the viewer or on the order the
    /// items were chosen in; only the rows naming the viewer's own non-shared
    /// sources can differ between viewers.
    pub async fn preview(
        &self,
        viewer: Uuid,
        request: HandoffPreviewRequestWire,
    ) -> Result<HandoffPreviewWire, WorkbenchError> {
        let target = target(&request.target)?;
        let purpose = purpose(&request.purpose)?;
        let selections = selections(&request.items)?;
        let snapshot = self.member_snapshot(viewer, request.topic_id).await?;
        // A re-delivery is checked on the same snapshot before anything is
        // judged: the earlier export, its delivery, the chain and the target.
        let earlier = match request.redelivers {
            Some(previous) => {
                let state = fold_delivery(&snapshot)?;
                let same =
                    same_target(self.content.as_ref(), &state, previous, &request.target).await?;
                check(&snapshot.access.facts, &state, viewer, previous, same)?;
                Some((previous, state))
            }
            None => None,
        };
        let judged = judge_handoff(
            viewer,
            &snapshot,
            self.content.as_ref(),
            target,
            purpose,
            &selections,
        )
        .await
        .map_err(Refusal::into_read_error)?;
        self.recheck(viewer, &snapshot).await?;
        let exportable = judged.all_allowed && judged.bundle.is_some();
        let redelivery = match &earlier {
            Some((previous, state)) => {
                let record = state.export(*previous).ok_or(WorkbenchError::Unavailable)?;
                Some(HandoffRedeliveryPreviewWire {
                    previous_export: *previous,
                    rows: redelivery_rows(&record.exported.items, &judged.items),
                    identical: judged
                        .bundle
                        .as_ref()
                        .is_some_and(|bundle| bundle.sha256 == record.exported.bundle_sha256),
                })
            }
            None => None,
        };
        let (bundle_json, bundle_sha256) = match judged.bundle {
            Some(bundle) => (Some(bundle.json), Some(bundle.sha256)),
            None => (None, None),
        };
        Ok(HandoffPreviewWire {
            schema_version: 1,
            topic_version: judged.topic_version,
            read_at_micros: self.clock.now_micros(),
            included: judged.included,
            excluded: judged.excluded,
            bundle_json,
            bundle_sha256,
            exportable,
            redelivery,
        })
    }
}

/// Judges every item with the one external-sharing decision. An item that
/// needs another item (a draft its official record, a relation both related
/// concepts) is excluded unless that item is itself allowed in this request.
fn decide(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    evaluated: &mut [Evaluated],
) -> Result<Vec<ExternalShareDecision>, WorkbenchError> {
    let judge = |facts| {
        AccessService::<dyn AccessReadPort>::external_share(viewer, &snapshot.access, facts)
    };
    // Items that need nothing are judged first: they are the ones the others
    // can need.
    let allowed: BTreeSet<HandoffItemKey> = evaluated
        .iter()
        .filter(|item| item.lineage_need.is_none())
        .filter(|item| judge(item.facts) == ExternalShareDecision::Allow)
        .map(|item| item.key)
        .collect();
    for item in evaluated.iter_mut() {
        item.facts.lineage_missing = item
            .lineage_need
            .filter(|_| item.needs.iter().any(|need| !allowed.contains(need)));
    }
    let decisions: Vec<_> = evaluated.iter().map(|item| judge(item.facts)).collect();
    if decisions.contains(&ExternalShareDecision::NotFound) {
        return Err(WorkbenchError::NotFound);
    }
    Ok(decisions)
}

/// The bundle of one judgement: its exact text and the SHA-256 of its bytes.
pub(super) struct Bundled {
    pub json: String,
    pub sha256: String,
}

/// What the one judgement of a handoff request found on one snapshot: the
/// preview's rows, the bundle, and what an export would record of it.
pub(super) struct Judgement {
    pub topic_version: u64,
    pub included: Vec<HandoffIncludedWire>,
    pub excluded: Vec<HandoffExcludedWire>,
    /// Every chosen item was allowed.
    pub all_allowed: bool,
    pub bundle: Option<Bundled>,
    /// The items the bundle carries, in the bundle's order.
    pub items: Vec<ExportedItem>,
    /// The recorded inputs of the bundle's texts, ordered and each once.
    pub inputs: Vec<ExportInput>,
    /// The versions, on the snapshot, of every stream other than the topic's
    /// own the judgement read.
    pub streams: BTreeMap<Uuid, u64>,
}

/// The one judgement of a handoff request, shared by the preview and the
/// export so the two can never disagree: every chosen item is judged on the
/// one `snapshot` with the one external-sharing decision, and the bundle is
/// assembled from the allowed items only. It reads no port but the content
/// store and writes nothing; the caller owns the final freshness check (a
/// light access recheck for a read, the topic-wide snapshot guard for a
/// commit).
pub(super) async fn judge_handoff(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    store: &dyn ContentStorePort,
    target: String,
    purpose: String,
    selections: &[Selection],
) -> Result<Judgement, Refusal> {
    let cache = CachedContent::new(store);
    let context = Context::of(viewer, snapshot, &cache)?;
    let index = context.index().await?;
    let mut evaluated = Vec::with_capacity(selections.len());
    for Selection { item, confirmed } in selections {
        evaluated.push(context.evaluate(&index, item, *confirmed).await?);
    }
    evaluated.sort_by_key(|item| item.key);
    if evaluated.iter().any(|item| !item.facts.common_visible) {
        return Err(Refusal::SelectionChanged);
    }
    let decisions = decide(viewer, snapshot, &mut evaluated)?;

    let mut included = Vec::new();
    let mut excluded = Vec::new();
    let mut parts = Vec::new();
    let mut items = Vec::new();
    let mut inputs = Vec::new();
    let mut all_allowed = true;
    for (item, decision) in evaluated.into_iter().zip(decisions) {
        match decision {
            ExternalShareDecision::Allow => {
                included.push(HandoffIncludedWire {
                    title: item.title.clone(),
                });
                parts.push(item.part);
                items.extend(item.exported);
                inputs.extend(item.inputs);
            }
            ExternalShareDecision::Excluded(exclusion) => {
                all_allowed = false;
                excluded.push(HandoffExcludedWire {
                    reason: reason(exclusion, &item.title),
                    title: item.title,
                });
            }
            ExternalShareDecision::NotFound => return Err(WorkbenchError::NotFound.into()),
        }
    }
    // The viewer's own materials that keep a concept or relation out of
    // every handoff, each once, titled by the source itself.
    for (title, connector) in &index.own_private {
        excluded.push(HandoffExcludedWire {
            reason: if *connector {
                connector_source_reason(title)
            } else {
                private_source_reason(title)
            },
            title: title.clone(),
        });
    }

    let topic_version = snapshot.access.facts.version;
    let topic_id = snapshot.access.facts.topic_id;
    let bundle = if parts.iter().any(|part| !matches!(part, Part::Missing)) {
        let title = context.fold.title_ref();
        let purpose_ref = context.fold.purpose_ref();
        let header = TopicHeader {
            title: topic_text(&cache, title).await?,
            purpose: topic_text(&cache, purpose_ref).await?,
            context_version: topic_version,
        };
        inputs.extend(topic_inputs(snapshot, title, purpose_ref));
        assemble(target, purpose, header, parts, &context.inputs)
    } else {
        None
    };
    let bundled = bundle
        .as_ref()
        .map(encode)
        .transpose()?
        .map(|(json, sha256)| Bundled { json, sha256 });
    if bundled.is_none() {
        items.clear();
        inputs.clear();
    }
    let mut inputs = attributed(snapshot, inputs);
    inputs.sort_by_key(ExportInput::sort_key);
    inputs.dedup();

    let mut streams = context.inputs.streams(topic_id);
    streams.insert(concept_stream_id(topic_id), context.concepts.version);
    streams.insert(client_relay_stream_id(topic_id), context.relay.version);
    Ok(Judgement {
        topic_version,
        included,
        excluded,
        all_allowed,
        bundle: bundled,
        items,
        inputs,
        streams,
    })
}

/// The topic's title or purpose text; a topic whose own text is missing is a
/// storage fault and fails the judgement, never an empty header.
async fn topic_text(
    content: &dyn ContentStorePort,
    reference: Option<&crate::ContentRef>,
) -> Result<String, WorkbenchError> {
    let reference = reference.ok_or(WorkbenchError::Unavailable)?;
    content
        .get(reference)
        .await?
        .ok_or(WorkbenchError::Unavailable)
}

/// The events the bundle's topic title and purpose come from, with those
/// texts.
fn topic_inputs(
    snapshot: &WorkbenchSnapshot,
    title: Option<&crate::ContentRef>,
    purpose: Option<&crate::ContentRef>,
) -> Vec<ExportInput> {
    let mut inputs = Vec::new();
    for recorded in &snapshot.events {
        let carried = match &recorded.event {
            DomainEvent::TopicOpened(opened) => [Some(&opened.title), Some(&opened.purpose)],
            DomainEvent::TopicPurposeRevised(revised) => [Some(&revised.purpose), None],
            _ => continue,
        };
        for reference in carried.into_iter().flatten() {
            if Some(reference) == title || Some(reference) == purpose {
                inputs.push(ExportInput {
                    event_id: recorded.header.event_id,
                    content: Some(reference.clone()),
                });
            }
        }
    }
    inputs
}

/// The content references an event writes that a bundle can carry.
fn written(event: &DomainEvent) -> Vec<&ContentRef> {
    match event {
        DomainEvent::TopicOpened(event) => vec![&event.title, &event.purpose],
        DomainEvent::TopicPurposeRevised(event) => vec![&event.purpose],
        DomainEvent::TopicInvariantProposed(event) => vec![&event.statement],
        DomainEvent::TopicInvariantRevised(event) => vec![&event.statement],
        DomainEvent::MaterialRegistered(event) => vec![&event.title, &event.body],
        DomainEvent::MaterialRevised(event) => vec![&event.body],
        DomainEvent::ClaimRecorded(event) => std::iter::once(&event.body)
            .chain(event.condition.iter())
            .collect(),
        DomainEvent::ClaimReviewed(event) => event.condition.iter().collect(),
        DomainEvent::ObjectionRaised(event) => vec![&event.reason],
        DomainEvent::DecisionOfficialized(event) => std::iter::once(&event.wording)
            .chain(event.conditions.iter())
            .chain(event.uncertainty.iter())
            .collect(),
        DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(event)) => {
            vec![&event.body]
        }
        DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftPartsRegenerated(event)) => {
            vec![&event.body]
        }
        DomainEvent::Concept(ConceptEvent::ConceptCreated(event)) => vec![&event.term, &event.text],
        DomainEvent::Concept(ConceptEvent::MeaningAdded(event)) => vec![&event.text],
        DomainEvent::Concept(ConceptEvent::MeaningCorrected(event)) => vec![&event.text],
        DomainEvent::Concept(ConceptEvent::RelationRecorded(event)) => {
            event.condition.iter().collect()
        }
        DomainEvent::Concept(ConceptEvent::RelationCorrected(event)) => {
            event.condition.iter().collect()
        }
        _ => Vec::new(),
    }
}

/// Every recorded input with a text names the event that wrote that text.
/// The judgement lists an input under the event its lineage comes from (a
/// dispute under its relation, a material title under the citing meaning,
/// evidence under the material's latest revision); when that event does not
/// itself write the text, the input names the first event of the snapshot
/// that does, and the lineage event stays as an input without a text. A text
/// no event of the snapshot writes keeps its lineage event.
fn attributed(snapshot: &WorkbenchSnapshot, inputs: Vec<ExportInput>) -> Vec<ExportInput> {
    if inputs.is_empty() {
        return inputs;
    }
    let mut writers: BTreeMap<(Uuid, u64), Uuid> = BTreeMap::new();
    let mut writes: BTreeSet<(Uuid, (Uuid, u64))> = BTreeSet::new();
    for recorded in &snapshot.events {
        for reference in written(&recorded.event) {
            let key = (reference.content_id, reference.version);
            writers.entry(key).or_insert(recorded.header.event_id);
            writes.insert((recorded.header.event_id, key));
        }
    }
    let mut attributed = Vec::with_capacity(inputs.len());
    for input in inputs {
        let Some(key) = input
            .content
            .as_ref()
            .map(|content| (content.content_id, content.version))
        else {
            attributed.push(input);
            continue;
        };
        match writers.get(&key) {
            Some(writer) if !writes.contains(&(input.event_id, key)) => {
                attributed.push(ExportInput {
                    event_id: *writer,
                    content: input.content,
                });
                attributed.push(ExportInput {
                    event_id: input.event_id,
                    content: None,
                });
            }
            _ => attributed.push(input),
        }
    }
    attributed
}
