// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The judgement of each chosen item (and each candidate) on the one
//! snapshot of a request: what the item is now, whether it still equals what
//! the member chose, whether every text it needs can be read, and the bundle
//! part it would contribute. Only common-visible inputs are ever read here.
use super::Refusal;
use crate::services::artifact_generated::{DraftStanding, GeneratedInputs};
use crate::services::body_if_present;
use crate::services::client_relay::{fold_client_relay, official_client_review};
use crate::services::concept::fold_concepts;
use crate::services::connector_lineage::ConnectorLineage;
use crate::services::official::CurrentOfficial;
use crate::services::reconsideration::OfficialAgreementState;
use crate::services::workbench::{Fold, WorkbenchError};
use crate::{
    AccessReadPort, AccessService, ContentRef, ContentStorePort, GeneratedArtifactKind, Uuid,
    WorkbenchSnapshot,
};
use ideapot_domain::access::ExternalShareFacts;
use ideapot_domain::client_relay::ClientRelayState;
use ideapot_domain::concept::{ConceptSource, ConceptState, RelationType};
use ideapot_domain::delivery::{
    ExportInput, ExportedItem, ExportedMeaning, HandoffItemKey, HandoffItemRef, LineageNeed,
    StaleKind,
};
use ideapot_wire::{
    BundleAgreementStateV1, BundleAgreementV1, BundleArtifactV1, BundleClientReviewStateV1,
    BundleClientReviewV1, BundleConceptV1, BundleEndV1, BundleMeaningV1, BundleOfficialV1,
    BundleRelationKindV1, BundleRelationV1, BundleSourceV1, ClientReviewOutcomeWire,
    ResultRelayCurrencyWire,
};
use std::collections::{BTreeMap, BTreeSet};

/// The request's one snapshot, folded once, and the ports a judgement reads.
pub(crate) struct Context<'a> {
    pub viewer: Uuid,
    pub snapshot: &'a WorkbenchSnapshot,
    pub content: &'a dyn ContentStorePort,
    pub inputs: GeneratedInputs,
    pub concepts: ConceptState,
    pub relay: ClientRelayState,
    pub fold: Fold,
    /// The records of the topic that rest on a connector material.
    pub connector: ConnectorLineage,
}

/// What an allowed item adds to the bundle.
pub(super) enum Part {
    Official(Box<BundleOfficialV1>),
    Draft(Box<BundleArtifactV1>),
    Concept(Box<BundleConceptV1>),
    Relation(Box<BundleRelationV1>),
    /// Nothing can be read, so nothing is carried (the item is unavailable).
    Missing,
}

/// One chosen item judged on the snapshot: its title, the facts of the
/// external-sharing judgement known from the item alone and the bundle part
/// it would add. `common_visible` is derived from the item's whole recorded
/// lineage: an item resting on any input that is not written for every topic
/// member is never externally eligible, and no text of it is carried.
pub(super) struct Evaluated {
    pub key: HandoffItemKey,
    pub title: String,
    pub facts: ExternalShareFacts,
    pub part: Part,
    /// What the item needs in the same bundle, when anything.
    pub lineage_need: Option<LineageNeed>,
    pub needs: Vec<HandoffItemKey>,
    /// What the bundle carries of this item, for the export record; set only
    /// with its part.
    pub exported: Option<ExportedItem>,
    /// The recorded inputs of the texts this item adds to the bundle.
    pub inputs: Vec<ExportInput>,
}

impl Evaluated {
    fn new(key: HandoffItemKey, title: String, confirmed: bool, common_visible: bool) -> Self {
        Self {
            key,
            title,
            facts: ExternalShareFacts {
                member: true,
                common_visible,
                readable: true,
                stale: None,
                lineage_missing: None,
                confirmed,
            },
            part: Part::Missing,
            lineage_need: None,
            needs: Vec::new(),
            exported: None,
            inputs: Vec::new(),
        }
    }
}

pub(super) fn relation_kind(relation_type: RelationType) -> (BundleRelationKindV1, &'static str) {
    match relation_type {
        RelationType::DependsOn => (BundleRelationKindV1::DependsOn, "depends on"),
        RelationType::Disputes => (BundleRelationKindV1::Disputes, "disputes"),
        RelationType::RelatedTo => (BundleRelationKindV1::RelatedTo, "related to"),
    }
}

pub(super) fn official_title(version: u64) -> String {
    format!("Official record v{version}")
}

pub(super) fn draft_title(kind: GeneratedArtifactKind, version: u64) -> String {
    format!("{} draft v{version}", GeneratedInputs::kind_label(kind))
}

pub(super) fn concept_title(concept: u64, term: Option<&str>) -> String {
    match term {
        Some(term) => format!("Concept {concept}: {term}"),
        None => format!("Concept {concept}"),
    }
}

pub(super) fn relation_title(
    relation: u64,
    from: &ideapot_domain::concept::MeaningEnd,
    relation_type: RelationType,
    to: &ideapot_domain::concept::MeaningEnd,
) -> String {
    format!(
        "Relation {relation}: Concept {} meaning {} {} Concept {} meaning {}",
        from.concept,
        from.meaning,
        relation_kind(relation_type).1,
        to.concept,
        to.meaning
    )
}

/// The agreement of the current official record, as a count and a state; the
/// members who agreed are never named.
fn agreement_bundle(current: &CurrentOfficial) -> BundleAgreementV1 {
    let (state, since) = match current.agreement {
        OfficialAgreementState::Current => (BundleAgreementStateV1::Current, None),
        OfficialAgreementState::UnderReconsideration {
            since_topic_version,
            ..
        } => (
            BundleAgreementStateV1::UnderReconsideration,
            Some(since_topic_version),
        ),
        OfficialAgreementState::NotCurrent { .. } => (BundleAgreementStateV1::NotCurrent, None),
    };
    BundleAgreementV1 {
        state,
        agreed_members: current.record.agreements.len() as u64,
        since_topic_version: since,
    }
}

/// The client's review of the current official record, apart from the team's
/// agreement: no relay of this record, a relay still awaiting the response,
/// or the response recorded (with the version it is about when it no longer
/// stands for the current record).
fn client_review_bundle(
    relay: &ClientRelayState,
    current: &CurrentOfficial,
) -> Result<BundleClientReviewV1, WorkbenchError> {
    let (latest_relay, review) = official_client_review(relay, current)?;
    if let Some(review) = review {
        let state = match review.outcome {
            ClientReviewOutcomeWire::Accepted => BundleClientReviewStateV1::Accepted,
            ClientReviewOutcomeWire::ConditionallyAccepted => {
                BundleClientReviewStateV1::ConditionallyAccepted
            }
            ClientReviewOutcomeWire::NotAccepted => BundleClientReviewStateV1::NotAccepted,
            ClientReviewOutcomeWire::ChangeRequested => BundleClientReviewStateV1::ChangeRequested,
        };
        return Ok(BundleClientReviewV1 {
            state,
            official_version: (review.currency != ResultRelayCurrencyWire::Current)
                .then_some(review.official_version),
        });
    }
    let awaiting = latest_relay
        .is_some_and(|relayed| relayed.official_version == current.record.official_version);
    Ok(BundleClientReviewV1 {
        state: if awaiting {
            BundleClientReviewStateV1::AwaitingResponse
        } else {
            BundleClientReviewStateV1::NotRelayed
        },
        official_version: None,
    })
}

/// The lineage of one concept: what its current meanings cite.
pub(super) struct ConceptLineage {
    /// A cited material is not written for every member (Registrant, Only me,
    /// shared with some members, or of another topic): the concept's
    /// provenance is not common-visible, withdrawn or not.
    pub private: bool,
    /// A common-visible cited source is withdrawn, access-lost, unconfirmed or
    /// unreadable.
    pub unavailable: bool,
    /// A cited source is no longer at the version the meaning cited.
    pub moved: bool,
    /// The sources every member can see, per current meaning, in meaning order.
    pub meanings: Vec<Vec<BundleSourceV1>>,
    /// The title references of those shared material sources, per meaning.
    pub titles: Vec<Vec<ContentRef>>,
}

/// The lineage of one relation: what it cites itself and its end concepts.
pub(super) struct RelationLineage {
    pub private: bool,
    pub unavailable: bool,
    pub moved: bool,
    /// The title references of the relation's shared material sources.
    pub titles: Vec<ContentRef>,
}

/// Every concept's and relation's lineage on the snapshot, judged once and
/// the same for every viewer, and the titles of the viewer's own materials
/// that keep something out (named to nobody else).
pub(super) struct Index {
    pub concepts: BTreeMap<u64, ConceptLineage>,
    pub relations: BTreeMap<u64, RelationLineage>,
    /// Titles of the viewer's own materials that keep a record out, with
    /// whether each is a connector copy (never shared, whoever it is shared
    /// with inside the topic).
    pub own_private: BTreeSet<(String, bool)>,
}

/// One list of sources as classified.
struct Cited {
    shared: Vec<BundleSourceV1>,
    private: bool,
    unavailable: bool,
    moved: bool,
    titles: Vec<ContentRef>,
}

impl<'a> Context<'a> {
    pub(crate) fn of(
        viewer: Uuid,
        snapshot: &'a WorkbenchSnapshot,
        content: &'a dyn ContentStorePort,
    ) -> Result<Self, WorkbenchError> {
        let fold = Fold::from_snapshot(snapshot);
        Ok(Self {
            viewer,
            snapshot,
            content,
            inputs: GeneratedInputs::of(snapshot, viewer)?,
            concepts: fold_concepts(snapshot)?,
            relay: fold_client_relay(snapshot)?,
            connector: ConnectorLineage::of(snapshot, &fold),
            fold,
        })
    }

    /// Classifies what a meaning or relation cites. A cited statement or
    /// material the snapshot does not hold is a storage fault (`Unavailable`),
    /// never skipped. A material written for every member is shared (its title
    /// read), unavailable when withdrawn or unreadable; any other material
    /// makes the lineage private. Every non-shared, not withdrawn material is
    /// read the same way whoever asks, so the work does not show whose it is;
    /// only its registrant gets its title back.
    async fn cite(
        &self,
        sources: &[ConceptSource],
        own_private: &mut BTreeSet<(String, bool)>,
    ) -> Result<Cited, WorkbenchError> {
        let mut cited = Cited {
            shared: Vec::new(),
            private: false,
            unavailable: false,
            moved: false,
            titles: Vec::new(),
        };
        let topic = self.snapshot.access.facts.topic_id;
        for source in sources {
            match source {
                ConceptSource::ClientStatement { statement, version } => {
                    let record = self
                        .relay
                        .statement(*statement)
                        .ok_or(WorkbenchError::Unavailable)?;
                    cited.moved |= record.version != *version;
                    cited.shared.push(BundleSourceV1::ClientStatement {
                        statement: *statement,
                        version: *version,
                    });
                }
                ConceptSource::Material {
                    material_id,
                    version,
                } => {
                    let refs = self
                        .fold
                        .materials
                        .get(material_id)
                        .ok_or(WorkbenchError::Unavailable)?;
                    let registration = &refs.registration;
                    let common = registration.topic_id == topic
                        && AccessService::<dyn AccessReadPort>::material_common_visible(
                            self.snapshot,
                            registration,
                            false,
                        );
                    if common {
                        if refs.excluded() {
                            cited.unavailable = true;
                            continue;
                        }
                        match body_if_present(self.content, &registration.title).await? {
                            Some(title) => {
                                cited.moved |= refs.version != *version;
                                cited.shared.push(BundleSourceV1::Material {
                                    title,
                                    version: *version,
                                });
                                cited.titles.push(registration.title.clone());
                            }
                            None => cited.unavailable = true,
                        }
                    } else {
                        cited.private = true;
                        if !refs.excluded() {
                            let title = body_if_present(self.content, &registration.title).await?;
                            if let Some(title) = title.filter(|_| {
                                registration.registered_by == self.viewer
                                    && AccessService::<dyn AccessReadPort>::material_visible(
                                        self.viewer,
                                        self.snapshot,
                                        registration,
                                    )
                            }) {
                                own_private.insert((title, registration.connector.is_some()));
                            }
                        }
                    }
                }
            }
        }
        Ok(cited)
    }

    /// Every concept's and relation's lineage, from the one snapshot.
    pub(super) async fn index(&self) -> Result<Index, WorkbenchError> {
        let mut own_private = BTreeSet::new();
        let mut concepts = BTreeMap::new();
        for record in &self.concepts.concepts {
            let mut lineage = ConceptLineage {
                private: false,
                unavailable: false,
                moved: false,
                meanings: Vec::new(),
                titles: Vec::new(),
            };
            for meaning in &record.meanings {
                let cited = self
                    .cite(&meaning.current.sources, &mut own_private)
                    .await?;
                lineage.private |= cited.private;
                lineage.unavailable |= cited.unavailable;
                lineage.moved |= cited.moved;
                lineage.meanings.push(cited.shared);
                lineage.titles.push(cited.titles);
            }
            lineage.private |= self.connector.contains_concept(record.concept);
            concepts.insert(record.concept, lineage);
        }
        let mut relations = BTreeMap::new();
        for record in self
            .concepts
            .relations
            .iter()
            .filter(|record| record.is_active())
        {
            let current = &record.current;
            let cited = self.cite(&current.sources, &mut own_private).await?;
            let ends_private = [current.from.concept, current.to.concept]
                .iter()
                .any(|end| concepts.get(end).is_none_or(|concept| concept.private));
            relations.insert(
                record.relation,
                RelationLineage {
                    private: cited.private
                        || ends_private
                        || self.connector.contains_relation(record.relation),
                    unavailable: cited.unavailable,
                    moved: cited.moved,
                    titles: cited.titles,
                },
            );
        }
        Ok(Index {
            concepts,
            relations,
            own_private,
        })
    }

    /// Judges one chosen item. An item that names nothing the topic holds is
    /// the one `Invalid` selection, the same for a missing number, a number of
    /// another topic and a version that never existed.
    pub(super) async fn evaluate(
        &self,
        index: &Index,
        item: &HandoffItemRef,
        confirmed: bool,
    ) -> Result<Evaluated, Refusal> {
        let mut evaluated = match item {
            HandoffItemRef::OfficialRecord { official_version } => {
                self.official(*official_version, confirmed).await?
            }
            HandoffItemRef::ArtifactDraft { kind, version } => {
                self.draft(*kind, *version, confirmed).await?
            }
            HandoffItemRef::Concept { concept, meanings } => {
                self.concept(index, *concept, meanings, confirmed).await?
            }
            HandoffItemRef::Relation { relation, version } => {
                self.relation(index, *relation, *version, confirmed).await?
            }
        };
        evaluated.lineage_need = item.lineage_need();
        Ok(evaluated)
    }

    async fn official(&self, version: u64, confirmed: bool) -> Result<Evaluated, Refusal> {
        let current = self.inputs.current().ok_or(Refusal::SelectionChanged)?;
        let now = current.record.official_version;
        if version == 0 || version > now {
            return Err(Refusal::SelectionChanged);
        }
        let mut evaluated = Evaluated::new(
            HandoffItemKey::OfficialRecord,
            official_title(version),
            confirmed,
            !self.inputs.private_lineage(),
        );
        evaluated.facts.stale = (version != now).then_some(StaleKind::ChangedSinceChosen);
        let bundle = self
            .inputs
            .official_bundle(
                self.content,
                agreement_bundle(current),
                client_review_bundle(&self.relay, current)?,
            )
            .await?;
        match bundle {
            Some(bundle) => {
                evaluated.exported = Some(ExportedItem::OfficialRecord {
                    official_version: now,
                    official_event_id: current.event_id,
                });
                evaluated.inputs = self.inputs.official_inputs();
                evaluated.part = Part::Official(Box::new(bundle));
            }
            None => evaluated.facts.readable = false,
        }
        Ok(evaluated)
    }

    async fn draft(
        &self,
        kind: GeneratedArtifactKind,
        version: u64,
        confirmed: bool,
    ) -> Result<Evaluated, Refusal> {
        let generated = self.inputs.generated();
        let record = generated
            .draft(kind, version)
            .ok_or(Refusal::SelectionChanged)?;
        let mut evaluated = Evaluated::new(
            HandoffItemKey::ArtifactDraft(kind),
            draft_title(kind, version),
            confirmed,
            !self.inputs.private_lineage() && !self.inputs.draft_private(record),
        );
        evaluated.needs = vec![HandoffItemKey::OfficialRecord];
        let newest = generated
            .latest(kind)
            .is_some_and(|newest| newest.generated.version == version);
        match self.inputs.standing(self.content, record).await? {
            DraftStanding::Unavailable => evaluated.facts.readable = false,
            DraftStanding::ReviewNeeded => {
                evaluated.facts.stale = Some(if newest {
                    StaleKind::ReviewNeeded
                } else {
                    StaleKind::ChangedSinceChosen
                });
            }
            DraftStanding::Current(body) => {
                evaluated.facts.stale = (!newest).then_some(StaleKind::ChangedSinceChosen);
                evaluated.exported = Some(ExportedItem::ArtifactDraft {
                    kind,
                    version,
                    draft_event_id: record.event_id,
                });
                evaluated.inputs = GeneratedInputs::draft_inputs(record);
                evaluated.part = Part::Draft(Box::new(self.inputs.draft_bundle(record, body)));
            }
        }
        Ok(evaluated)
    }

    async fn concept(
        &self,
        index: &Index,
        number: u64,
        meanings: &[(u64, u64)],
        confirmed: bool,
    ) -> Result<Evaluated, Refusal> {
        let record = self
            .concepts
            .concept(number)
            .ok_or(Refusal::SelectionChanged)?;
        let lineage = index
            .concepts
            .get(&number)
            .ok_or(WorkbenchError::Unavailable)?;
        for (meaning, version) in meanings {
            let found = record
                .meanings
                .iter()
                .find(|candidate| candidate.meaning == *meaning)
                .ok_or(Refusal::SelectionChanged)?;
            if *version == 0 || *version > found.current.version {
                return Err(Refusal::SelectionChanged);
            }
        }
        let same = meanings.len() == record.meanings.len()
            && record.meanings.iter().all(|meaning| {
                meanings
                    .iter()
                    .any(|(n, v)| *n == meaning.meaning && *v == meaning.current.version)
            });
        let term = body_if_present(self.content, &record.term).await?;
        let mut evaluated = Evaluated::new(
            HandoffItemKey::Concept(number),
            concept_title(number, term.as_deref()),
            confirmed,
            !lineage.private,
        );
        evaluated.facts.stale = if !same {
            Some(StaleKind::ChangedSinceChosen)
        } else {
            lineage.moved.then_some(StaleKind::ReviewNeeded)
        };
        let mut readable = term.is_some() && !lineage.unavailable;
        let mut bundled = Vec::with_capacity(record.meanings.len());
        for (meaning, sources) in record.meanings.iter().zip(&lineage.meanings) {
            let body = body_if_present(self.content, &meaning.current.text).await?;
            readable &= body.is_some();
            bundled.push(BundleMeaningV1 {
                meaning: meaning.meaning,
                version: meaning.current.version,
                text: body.unwrap_or_default(),
                sources: sources.clone(),
            });
        }
        evaluated.facts.readable = readable;
        if let (true, true, Some(term)) = (readable, !lineage.private, term) {
            let mut inputs = vec![ExportInput {
                event_id: record.event_id,
                content: Some(record.term.clone()),
            }];
            let mut carried = Vec::with_capacity(record.meanings.len());
            for (meaning, titles) in record.meanings.iter().zip(&lineage.titles) {
                carried.push(ExportedMeaning {
                    meaning: meaning.meaning,
                    version: meaning.current.version,
                });
                inputs.push(ExportInput {
                    event_id: meaning.current.event_id,
                    content: Some(meaning.current.text.clone()),
                });
                inputs.extend(titles.iter().map(|title| ExportInput {
                    event_id: meaning.current.event_id,
                    content: Some(title.clone()),
                }));
            }
            carried.sort_by_key(|meaning| meaning.meaning);
            evaluated.exported = Some(ExportedItem::Concept {
                concept: number,
                meanings: carried,
            });
            evaluated.inputs = inputs;
            evaluated.part = Part::Concept(Box::new(BundleConceptV1 {
                concept: number,
                term,
                meanings: bundled,
            }));
        }
        Ok(evaluated)
    }

    /// The meaning's current version; a stored relation whose end the concept
    /// stream does not hold is a storage fault, never an empty answer.
    pub(super) fn end(
        &self,
        end: &ideapot_domain::concept::MeaningEnd,
    ) -> Result<BundleEndV1, WorkbenchError> {
        let current = self
            .concepts
            .meaning(end.concept, end.meaning)
            .ok_or(WorkbenchError::Unavailable)?
            .current
            .version;
        Ok(BundleEndV1 {
            concept: end.concept,
            meaning: end.meaning,
            recorded_meaning_version: end.version,
            current_meaning_version: current,
        })
    }

    async fn relation(
        &self,
        index: &Index,
        number: u64,
        version: u64,
        confirmed: bool,
    ) -> Result<Evaluated, Refusal> {
        let record = self
            .concepts
            .relation(number)
            .ok_or(Refusal::SelectionChanged)?;
        let current = &record.current;
        if version == 0 || version > current.version {
            return Err(Refusal::SelectionChanged);
        }
        let from = self.end(&current.from)?;
        let to = self.end(&current.to)?;
        // A retracted relation has no lineage entry: it is unavailable.
        let lineage = index.relations.get(&number);
        let mut evaluated = Evaluated::new(
            HandoffItemKey::Relation(number),
            relation_title(number, &current.from, current.relation_type, &current.to),
            confirmed,
            lineage.is_none_or(|lineage| !lineage.private),
        );
        evaluated.facts.stale = if version != current.version {
            Some(StaleKind::ChangedSinceChosen)
        } else {
            lineage
                .is_some_and(|lineage| lineage.moved)
                .then_some(StaleKind::ReviewNeeded)
        };
        evaluated.needs = vec![
            HandoffItemKey::Concept(from.concept),
            HandoffItemKey::Concept(to.concept),
        ];
        let condition = match &current.condition {
            Some(reference) => body_if_present(self.content, reference).await?.map(Some),
            None => Some(None),
        };
        match (condition, lineage) {
            (Some(condition), Some(lineage)) if !lineage.unavailable => {
                evaluated.exported = Some(ExportedItem::Relation {
                    relation: number,
                    version: current.version,
                });
                let mut inputs = vec![ExportInput {
                    event_id: current.event_id,
                    content: current.condition.clone(),
                }];
                inputs.extend(lineage.titles.iter().map(|title| ExportInput {
                    event_id: current.event_id,
                    content: Some(title.clone()),
                }));
                evaluated.inputs = inputs;
                evaluated.part = Part::Relation(Box::new(BundleRelationV1 {
                    relation: number,
                    version: current.version,
                    kind: relation_kind(current.relation_type).0,
                    from,
                    to,
                    condition,
                }));
            }
            _ => evaluated.facts.readable = false,
        }
        Ok(evaluated)
    }
}
