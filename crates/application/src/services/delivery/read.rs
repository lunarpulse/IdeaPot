// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::bundle::{assemble, encode, TopicHeader};
use super::items::{
    concept_title, draft_title, official_title, relation_title, Context, Evaluated, Part,
};
use super::{purpose, selection_changed, selections, target, Selection};
use crate::services::artifact_generated::{DraftStanding, GeneratedInputs};
use crate::services::impact::CachedContent;
use crate::services::workbench::WorkbenchError;
use crate::{
    AccessReadPort, AccessService, ClockPort, ContentStorePort, LedgerPosition, Uuid,
    WorkbenchReadPort, WorkbenchSnapshot, GENERATED_ARTIFACT_KINDS,
};
use ideapot_domain::access::ExternalShareDecision;
use ideapot_domain::delivery::{HandoffExclusion, HandoffItemKey, LineageNeed, StaleKind};
use ideapot_wire::{
    HandoffCandidateWire, HandoffCandidatesWire, HandoffExcludedWire, HandoffIncludedWire,
    HandoffItemWire, HandoffMeaningWire, HandoffPreviewRequestWire, HandoffPreviewWire,
};
use std::collections::BTreeSet;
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
                let Some(record) = generated.latest(kind) else {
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
        self.recheck(viewer, &snapshot).await?;
        Ok((
            HandoffCandidatesWire {
                schema_version: 1,
                topic_version,
                read_at_micros: self.clock.now_micros(),
                items,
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
    /// found`), each item's judgement, the bundle, one light access recheck.
    /// Nothing is written. A request that names an item resting on a source
    /// not written for every member is the same `Invalid` as one naming
    /// nothing. The bundle bytes and hash do not depend on the viewer or on
    /// the order the items were chosen in; only the rows naming the viewer's
    /// own non-shared sources can differ between viewers.
    pub async fn preview(
        &self,
        viewer: Uuid,
        request: HandoffPreviewRequestWire,
    ) -> Result<HandoffPreviewWire, WorkbenchError> {
        let target = target(&request.target)?;
        let purpose = purpose(&request.purpose)?;
        let selections = selections(&request.items)?;
        let snapshot = self.member_snapshot(viewer, request.topic_id).await?;
        let cache = CachedContent::new(self.content.as_ref());
        let context = Context::of(viewer, &snapshot, &cache)?;
        let index = context.index().await?;
        let mut evaluated = Vec::with_capacity(selections.len());
        for Selection { item, confirmed } in &selections {
            evaluated.push(context.evaluate(&index, item, *confirmed).await?);
        }
        evaluated.sort_by_key(|item| item.key);
        if evaluated.iter().any(|item| !item.facts.common_visible) {
            return Err(selection_changed());
        }
        let decisions = decide(viewer, &snapshot, &mut evaluated)?;

        let mut included = Vec::new();
        let mut excluded = Vec::new();
        let mut parts = Vec::new();
        for (item, decision) in evaluated.into_iter().zip(decisions) {
            match decision {
                ExternalShareDecision::Allow => {
                    included.push(HandoffIncludedWire {
                        title: item.title.clone(),
                    });
                    parts.push(item.part);
                }
                ExternalShareDecision::Excluded(exclusion) => excluded.push(HandoffExcludedWire {
                    reason: reason(exclusion, &item.title),
                    title: item.title,
                }),
                ExternalShareDecision::NotFound => return Err(WorkbenchError::NotFound),
            }
        }
        // The viewer's own materials that keep a concept or relation out of
        // every handoff, each once, titled by the source itself.
        for title in &index.own_private {
            excluded.push(HandoffExcludedWire {
                reason: private_source_reason(title),
                title: title.clone(),
            });
        }

        let topic_version = snapshot.access.facts.version;
        let bundle = if parts.iter().any(|part| !matches!(part, Part::Missing)) {
            let header = TopicHeader {
                title: self.topic_text(&cache, context.fold.title_ref()).await?,
                purpose: self.topic_text(&cache, context.fold.purpose_ref()).await?,
                context_version: topic_version,
            };
            assemble(target, purpose, header, parts, &context.inputs)
        } else {
            None
        };
        let encoded = bundle.as_ref().map(encode).transpose()?;
        self.recheck(viewer, &snapshot).await?;
        let (bundle_json, bundle_sha256) = match encoded {
            Some((json, sha)) => (Some(json), Some(sha)),
            None => (None, None),
        };
        Ok(HandoffPreviewWire {
            schema_version: 1,
            topic_version,
            read_at_micros: self.clock.now_micros(),
            included,
            excluded,
            bundle_json,
            bundle_sha256,
        })
    }

    /// The topic's title or purpose text; a topic whose own text is missing
    /// is a storage fault and fails the preview, never an empty header.
    async fn topic_text(
        &self,
        content: &dyn ContentStorePort,
        reference: Option<&crate::ContentRef>,
    ) -> Result<String, WorkbenchError> {
        let reference = reference.ok_or(WorkbenchError::Unavailable)?;
        content
            .get(reference)
            .await?
            .ok_or(WorkbenchError::Unavailable)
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
