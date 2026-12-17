// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Which recorded facts of a topic derive from a connector material.
//!
//! A connector material's fetched text is the registrant's own copy: it, and
//! anything built on it, never reaches an AI prompt or an external handoff.
//! The marker is the closed one `MaterialRegistered.connector`, and the set is
//! followed only along edges the ledger records: a claim's *current*
//! citations, a claim's recorded `DependsOn` premises, an objection's claim
//! and cited evidence, a dispute's two endpoints, a meaning's current
//! `ConceptSource::Material`, the endpoints (the meaning version pinned and
//! the current one) and target of a concept relation or link, and the
//! premises of a decision wording. Nothing is inferred from text, and a
//! citation a later review dropped no longer derives.
//!
//! The classifier reads metadata only (never a content body), so a consumer
//! can judge a record before it reads that record's body.

use std::collections::{BTreeMap, BTreeSet};

use ideapot_domain::concept::{ConceptEvent, ConceptSource, LinkTarget, MeaningEnd};

use super::workbench::Fold;
use crate::{DomainEvent, MaterialCitation, RelationKind, Uuid, WorkbenchSnapshot};

/// A meaning version as a relation or link pins it: concept, meaning, version.
type MeaningKey = (u64, u64, u64);

/// The connector-derived records of one topic at one snapshot.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ConnectorLineage {
    materials: BTreeSet<Uuid>,
    claims: BTreeSet<Uuid>,
    objections: BTreeSet<Uuid>,
    disputes: BTreeSet<(Uuid, Uuid)>,
    concepts: BTreeSet<u64>,
    relations: BTreeSet<u64>,
    links: BTreeSet<Uuid>,
    wordings: BTreeSet<u64>,
    /// Claim recordings and reviews whose own citations name a connector
    /// material, kept even after a later review dropped the citation: the
    /// claim as a stored draft or output read it.
    claim_events: BTreeSet<Uuid>,
}

impl ConnectorLineage {
    /// Judges `snapshot` through its `fold` (built from the same snapshot).
    pub(crate) fn of(snapshot: &WorkbenchSnapshot, fold: &Fold) -> Self {
        let materials: BTreeSet<Uuid> = fold
            .materials
            .iter()
            .filter(|(_, material)| material.registration.connector.is_some())
            .map(|(id, _)| *id)
            .collect();
        Self::of_materials(snapshot, fold, materials)
    }

    /// The records that derive from exactly `materials`, by the same judgment
    /// as [`Self::of`], which passes every connector material. A deletion
    /// request asks it about the one material it names.
    pub(crate) fn of_materials(
        snapshot: &WorkbenchSnapshot,
        fold: &Fold,
        materials: BTreeSet<Uuid>,
    ) -> Self {
        if materials.is_empty() {
            return Self::default();
        }
        let cites = |citations: &[MaterialCitation]| {
            citations
                .iter()
                .any(|citation| materials.contains(&citation.material_id))
        };
        let cites_source = |sources: &[ConceptSource]| {
            sources.iter().any(|source| {
                matches!(
                    source,
                    ConceptSource::Material { material_id, .. } if materials.contains(material_id)
                )
            })
        };

        let mut claims: BTreeSet<Uuid> = fold
            .claims
            .iter()
            .filter(|(_, claim)| cites(&claim.current.evidence))
            .map(|(id, _)| *id)
            .collect();
        // A claim that depends on a derived premise rests on it too.
        loop {
            let before = claims.len();
            for relation in &fold.relations {
                if relation.kind == RelationKind::DependsOn
                    && claims.contains(&relation.related_claim_id)
                {
                    claims.insert(relation.claim_id);
                }
            }
            if claims.len() == before {
                break;
            }
        }
        let disputes: BTreeSet<(Uuid, Uuid)> = fold
            .relations
            .iter()
            .filter(|relation| {
                relation.kind == RelationKind::Disputes
                    && (claims.contains(&relation.claim_id)
                        || claims.contains(&relation.related_claim_id))
            })
            .map(|relation| (relation.claim_id, relation.related_claim_id))
            .collect();

        let mut objections = BTreeSet::new();
        let mut wordings = BTreeSet::new();
        let mut claim_events = BTreeSet::new();
        // The newest recorded version of each concept record names its
        // current sources and ends; a retraction does not clear a derivation.
        let mut meanings: BTreeMap<(u64, u64), &[ConceptSource]> = BTreeMap::new();
        // Every recorded meaning version keeps its own sources: a relation or
        // link pins the version it was recorded against, and a later file
        // sourced version does not erase what that version rested on.
        let mut pinned: BTreeSet<(u64, u64, u64)> = BTreeSet::new();
        let mut relation_state: BTreeMap<u64, ([MeaningKey; 2], &[ConceptSource])> =
            BTreeMap::new();
        let mut link_state: BTreeMap<Uuid, (MeaningKey, LinkTarget, &[ConceptSource])> =
            BTreeMap::new();
        let key = |end: &MeaningEnd| (end.concept, end.meaning, end.version);
        for recorded in &snapshot.events {
            match &recorded.event {
                DomainEvent::ClaimRecorded(e) if cites(&e.evidence) => {
                    claim_events.insert(recorded.header.event_id);
                }
                DomainEvent::ClaimReviewed(e) if cites(&e.evidence) => {
                    claim_events.insert(recorded.header.event_id);
                }
                DomainEvent::ObjectionRaised(raised) => {
                    if claims.contains(&raised.claim_id)
                        || raised
                            .cited_evidence
                            .as_ref()
                            .is_some_and(|citation| materials.contains(&citation.material_id))
                    {
                        objections.insert(raised.objection_id);
                    }
                }
                DomainEvent::DecisionProposed(proposed) => {
                    if premises_derived(proposed.premises.as_deref(), &claims) {
                        wordings.insert(1);
                    }
                }
                DomainEvent::DecisionRevised(revised) => {
                    if premises_derived(revised.premises.as_deref(), &claims) {
                        wordings.insert(revised.wording_version);
                    }
                }
                DomainEvent::Concept(event) => match event {
                    ConceptEvent::ConceptCreated(e) => {
                        meanings.insert((e.concept, e.meaning), &e.sources);
                        if cites_source(&e.sources) {
                            pinned.insert((e.concept, e.meaning, e.version));
                        }
                    }
                    ConceptEvent::MeaningAdded(e) => {
                        meanings.insert((e.concept, e.meaning), &e.sources);
                        if cites_source(&e.sources) {
                            pinned.insert((e.concept, e.meaning, e.version));
                        }
                    }
                    ConceptEvent::MeaningCorrected(e) => {
                        meanings.insert((e.concept, e.meaning), &e.sources);
                        if cites_source(&e.sources) {
                            pinned.insert((e.concept, e.meaning, e.version));
                        }
                    }
                    ConceptEvent::RelationRecorded(e) => {
                        relation_state.insert(
                            e.relation,
                            ([key(&e.from), key(&e.to)], e.sources.as_slice()),
                        );
                    }
                    ConceptEvent::RelationCorrected(e) => {
                        relation_state.insert(
                            e.relation,
                            ([key(&e.from), key(&e.to)], e.sources.as_slice()),
                        );
                    }
                    ConceptEvent::MeaningLinkRecorded(e) => {
                        link_state
                            .insert(e.link_id, (key(&e.meaning), e.target, e.sources.as_slice()));
                    }
                    ConceptEvent::MeaningLinkCorrected(e) => {
                        link_state
                            .insert(e.link_id, (key(&e.meaning), e.target, e.sources.as_slice()));
                    }
                    ConceptEvent::RelationRetracted(_) | ConceptEvent::MeaningLinkRetracted(_) => {}
                },
                _ => {}
            }
        }
        let concepts: BTreeSet<u64> = meanings
            .iter()
            .filter(|(_, sources)| cites_source(sources))
            .map(|((concept, _), _)| *concept)
            .collect();
        let relations: BTreeSet<u64> = relation_state
            .iter()
            .filter(|(_, (ends, sources))| {
                cites_source(sources)
                    || ends
                        .iter()
                        .any(|end| concepts.contains(&end.0) || pinned.contains(end))
            })
            .map(|(relation, _)| *relation)
            .collect();
        let links: BTreeSet<Uuid> = link_state
            .iter()
            .filter(|(_, (end, target, sources))| {
                concepts.contains(&end.0)
                    || pinned.contains(end)
                    || cites_source(sources)
                    || match target {
                        LinkTarget::Claim { claim_id, .. } => claims.contains(claim_id),
                        LinkTarget::Decision { wording_version }
                        | LinkTarget::Official {
                            wording_version, ..
                        } => wordings.contains(wording_version),
                        LinkTarget::Statement { .. } => false,
                    }
            })
            .map(|(link, _)| *link)
            .collect();

        Self {
            materials,
            claims,
            objections,
            disputes,
            concepts,
            relations,
            links,
            wordings,
            claim_events,
        }
    }

    /// No connector material is recorded, so nothing derives from one.
    pub fn is_empty(&self) -> bool {
        self.materials.is_empty()
    }

    pub fn contains_material(&self, material_id: Uuid) -> bool {
        self.materials.contains(&material_id)
    }

    pub fn contains_claim(&self, claim_id: Uuid) -> bool {
        self.claims.contains(&claim_id)
    }

    pub fn contains_objection(&self, objection_id: Uuid) -> bool {
        self.objections.contains(&objection_id)
    }

    /// A dispute record whose either endpoint is derived.
    pub fn contains_dispute(&self, from: Uuid, to: Uuid) -> bool {
        self.disputes.contains(&(from, to))
    }

    pub(crate) fn claims(&self) -> &BTreeSet<Uuid> {
        &self.claims
    }

    pub(crate) fn objections(&self) -> &BTreeSet<Uuid> {
        &self.objections
    }

    /// Each dispute as its two claim ids.
    pub(crate) fn disputes(&self) -> &BTreeSet<(Uuid, Uuid)> {
        &self.disputes
    }

    pub(crate) fn concepts(&self) -> &BTreeSet<u64> {
        &self.concepts
    }

    pub(crate) fn relations(&self) -> &BTreeSet<u64> {
        &self.relations
    }

    pub(crate) fn links(&self) -> &BTreeSet<Uuid> {
        &self.links
    }

    pub(crate) fn wordings(&self) -> &BTreeSet<u64> {
        &self.wordings
    }

    pub fn contains_concept(&self, concept: u64) -> bool {
        self.concepts.contains(&concept)
    }

    pub fn contains_relation(&self, relation: u64) -> bool {
        self.relations.contains(&relation)
    }

    pub fn contains_link(&self, link_id: Uuid) -> bool {
        self.links.contains(&link_id)
    }

    /// Whether the claim recorded or reviewed by `event_id` cited a connector
    /// material at that version, whatever the claim cites now.
    pub fn claim_event_cited(&self, event_id: Uuid) -> bool {
        self.claim_events.contains(&event_id)
    }

    /// A decision wording version with a derived premise claim.
    pub fn contains_wording(&self, wording_version: u64) -> bool {
        self.wordings.contains(&wording_version)
    }

    /// Whether any of the citations names a connector material, at any
    /// version.
    pub fn cites(&self, citations: &[MaterialCitation]) -> bool {
        citations
            .iter()
            .any(|citation| self.materials.contains(&citation.material_id))
    }

    /// How many member-visible records (claims, disputes, objections) derive
    /// from a connector material: the one number an omission marker may show,
    /// since it names no material, title or source.
    pub fn viewer_safe_count(&self) -> usize {
        self.claims.len() + self.disputes.len() + self.objections.len()
    }

    /// Whether a recorded event is one of the derived records themselves: a
    /// derived claim's recording or review, a derived dispute, or an event of
    /// a derived objection. Used to judge an output by the events it recorded
    /// as inputs.
    pub fn derives(&self, event: &DomainEvent) -> bool {
        match event {
            DomainEvent::ClaimRecorded(e) => self.claims.contains(&e.claim_id),
            DomainEvent::ClaimReviewed(e) => self.claims.contains(&e.claim_id),
            DomainEvent::ClaimRelated(e) => {
                e.kind == RelationKind::Disputes
                    && self.disputes.contains(&(e.claim_id, e.related_claim_id))
            }
            DomainEvent::ObjectionRaised(e) => self.objections.contains(&e.objection_id),
            DomainEvent::ObjectionPositionMaintained(e) => {
                self.objections.contains(&e.objection_id)
            }
            DomainEvent::ObjectionResolved(e) => self.objections.contains(&e.objection_id),
            _ => false,
        }
    }
}

fn premises_derived(premises: Option<&[Uuid]>, claims: &BTreeSet<Uuid>) -> bool {
    premises
        .unwrap_or_default()
        .iter()
        .any(|premise| claims.contains(premise))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        canonicalize, Actor, ActorKind, ClaimRecorded, ClaimRelated, ClaimReviewed, ConnectorKind,
        ConnectorSource, ContentRef, ContributionForm, EpistemicState, EventHeader,
        MaterialAudience, MaterialRegistered, ObjectionRaised, RecordedDomainEvent, SourceBoundary,
    };
    use ideapot_domain::agreement::DecisionProposed;
    use ideapot_domain::concept::{ConceptCreated, MeaningLinkRecorded, RelationRecorded};
    use ideapot_domain::concept::{MeaningEnd, RelationType};

    const TOPIC: u128 = 1;
    const MEMBER: u128 = 2;
    const CONNECTOR_DOC: u128 = 10;
    const OTHER_CONNECTOR_DOC: u128 = 11;
    const FILE_DOC: u128 = 12;

    fn id(value: u128) -> Uuid {
        Uuid::from_u128(value)
    }

    fn reference(value: u128) -> ContentRef {
        ContentRef {
            content_id: id(value),
            version: 1,
        }
    }

    fn recorded(seed: u128, stream: Uuid, event: DomainEvent) -> RecordedDomainEvent {
        RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: id(10_000 + seed),
                causation_id: id(90),
                correlation_id: id(90),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: id(MEMBER).to_string(),
                },
                recorded_at: 100,
                stream_id: stream,
                payload: canonicalize(&event),
            },
            event,
        }
    }

    fn material(number: u128, connector: bool) -> RecordedDomainEvent {
        recorded(
            number,
            id(number),
            DomainEvent::MaterialRegistered(MaterialRegistered {
                schema_version: 1,
                material_id: id(number),
                topic_id: id(TOPIC),
                title: reference(number + 100),
                body: reference(number + 200),
                original_location: None,
                source_revision: None,
                authored_at_micros: None,
                audience: if connector {
                    MaterialAudience::Registrant
                } else {
                    MaterialAudience::TopicMembers
                },
                registered_by: id(MEMBER),
                attachment: None,
                offline: None,
                connector: connector.then(|| ConnectorSource {
                    kind: ConnectorKind::Web,
                    connection: "fake-docs".into(),
                    provider: reference(number + 300),
                    boundary: SourceBoundary::ConnectionInternal,
                    collected_at_micros: 1,
                    version: None,
                    format: None,
                    body_sha256: None,
                    issue: None,
                    revision: None,
                    grant: None,
                    git: None,
                    conversation: None,
                }),
            }),
        )
    }

    fn cite(number: u128) -> MaterialCitation {
        MaterialCitation {
            material_id: id(number),
            version: 1,
        }
    }

    fn claim(number: u128, cited: &[u128]) -> RecordedDomainEvent {
        recorded(
            number,
            id(number),
            DomainEvent::ClaimRecorded(ClaimRecorded {
                proposal_origin: None,
                schema_version: 1,
                claim_id: id(number),
                topic_id: id(TOPIC),
                body: reference(number + 100),
                form: ContributionForm::Claim,
                state: EpistemicState::Uncertainty,
                evidence: cited.iter().map(|number| cite(*number)).collect(),
                interprets: None,
                condition: None,
                scope: None,
                review_result: None,
                contributor: id(MEMBER),
            }),
        )
    }

    fn revise(seed: u128, target: u128, cited: &[u128]) -> RecordedDomainEvent {
        recorded(
            seed,
            id(target),
            DomainEvent::ClaimReviewed(ClaimReviewed {
                schema_version: 1,
                claim_id: id(target),
                topic_id: id(TOPIC),
                state: EpistemicState::Uncertainty,
                evidence: cited.iter().map(|number| cite(*number)).collect(),
                condition: None,
                result: reference(seed + 100),
                reviewer: id(MEMBER),
                interprets: None,
            }),
        )
    }

    fn related(seed: u128, from: u128, to: u128, kind: RelationKind) -> RecordedDomainEvent {
        recorded(
            seed,
            id(from),
            DomainEvent::ClaimRelated(ClaimRelated {
                schema_version: 1,
                claim_id: id(from),
                topic_id: id(TOPIC),
                related_claim_id: id(to),
                kind,
                recorded_by: id(MEMBER),
            }),
        )
    }

    fn snapshot(events: Vec<RecordedDomainEvent>) -> WorkbenchSnapshot {
        WorkbenchSnapshot {
            access: crate::TopicAccessSnapshot {
                facts: crate::TopicAccessFacts {
                    topic_id: id(TOPIC),
                    members: BTreeSet::from([id(MEMBER)]),
                    related: BTreeSet::new(),
                    version: 1,
                },
                authorization_position: crate::LedgerPosition(10),
            },
            events,
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        }
    }

    fn derive(events: Vec<RecordedDomainEvent>) -> ConnectorLineage {
        let snapshot = snapshot(events);
        let fold = Fold::from_snapshot(&snapshot);
        ConnectorLineage::of(&snapshot, &fold)
    }

    fn materials() -> Vec<RecordedDomainEvent> {
        vec![
            material(CONNECTOR_DOC, true),
            material(OTHER_CONNECTOR_DOC, true),
            material(FILE_DOC, false),
        ]
    }

    #[test]
    fn a_claim_citing_a_connector_material_derives_and_a_file_citation_does_not() {
        let mut events = materials();
        events.extend([
            claim(20, &[CONNECTOR_DOC]),
            claim(21, &[FILE_DOC]),
            claim(22, &[]),
        ]);
        let lineage = derive(events);
        assert!(lineage.contains_material(id(CONNECTOR_DOC)));
        assert!(!lineage.contains_material(id(FILE_DOC)));
        assert!(lineage.contains_claim(id(20)));
        assert!(!lineage.contains_claim(id(21)));
        assert!(!lineage.contains_claim(id(22)));
        assert_eq!(lineage.viewer_safe_count(), 1);
    }

    #[test]
    fn a_claim_citing_a_file_and_a_connector_material_derives_at_any_version() {
        let mut events = materials();
        let mut mixed = claim(20, &[FILE_DOC]);
        if let DomainEvent::ClaimRecorded(event) = &mut mixed.event {
            event.evidence.push(MaterialCitation {
                material_id: id(OTHER_CONNECTOR_DOC),
                version: 7,
            });
        }
        events.push(mixed);
        let lineage = derive(events);
        assert!(lineage.contains_claim(id(20)));
        assert!(lineage.cites(&[MaterialCitation {
            material_id: id(CONNECTOR_DOC),
            version: 99,
        }]));
        assert!(!lineage.cites(&[cite(FILE_DOC)]));
    }

    #[test]
    fn a_claim_revised_to_drop_the_citation_is_no_longer_derived() {
        let mut events = materials();
        events.extend([claim(20, &[CONNECTOR_DOC]), revise(30, 20, &[FILE_DOC])]);
        let lineage = derive(events);
        assert!(!lineage.contains_claim(id(20)));
        assert_eq!(lineage.viewer_safe_count(), 0);
        // The material itself stays a connector material.
        assert!(lineage.contains_material(id(CONNECTOR_DOC)));
    }

    #[test]
    fn a_dispute_endpoint_or_an_objection_of_a_derived_claim_derives() {
        let mut events = materials();
        events.extend([
            claim(20, &[CONNECTOR_DOC]),
            claim(21, &[FILE_DOC]),
            claim(22, &[FILE_DOC]),
            related(40, 21, 20, RelationKind::Disputes),
            related(41, 21, 22, RelationKind::Disputes),
            recorded(
                50,
                id(51),
                DomainEvent::ObjectionRaised(ObjectionRaised {
                    schema_version: 1,
                    objection_id: id(51),
                    topic_id: id(TOPIC),
                    claim_id: id(20),
                    claim_version: 1,
                    cited_evidence: None,
                    reason: reference(52),
                    raised_by: id(MEMBER),
                }),
            ),
            // An objection to a file claim that itself cites a connector
            // material derives through its cited evidence.
            recorded(
                53,
                id(54),
                DomainEvent::ObjectionRaised(ObjectionRaised {
                    schema_version: 1,
                    objection_id: id(54),
                    topic_id: id(TOPIC),
                    claim_id: id(22),
                    claim_version: 1,
                    cited_evidence: Some(cite(OTHER_CONNECTOR_DOC)),
                    reason: reference(55),
                    raised_by: id(MEMBER),
                }),
            ),
            recorded(
                56,
                id(57),
                DomainEvent::ObjectionRaised(ObjectionRaised {
                    schema_version: 1,
                    objection_id: id(57),
                    topic_id: id(TOPIC),
                    claim_id: id(22),
                    claim_version: 1,
                    cited_evidence: Some(cite(FILE_DOC)),
                    reason: reference(58),
                    raised_by: id(MEMBER),
                }),
            ),
        ]);
        let lineage = derive(events);
        assert!(lineage.contains_dispute(id(21), id(20)));
        assert!(!lineage.contains_dispute(id(21), id(22)));
        assert!(!lineage.contains_claim(id(21)));
        assert!(lineage.contains_objection(id(51)));
        assert!(lineage.contains_objection(id(54)));
        assert!(!lineage.contains_objection(id(57)));
    }

    #[test]
    fn a_claim_depending_on_a_derived_premise_derives_transitively() {
        let mut events = materials();
        events.extend([
            claim(20, &[CONNECTOR_DOC]),
            claim(21, &[]),
            claim(22, &[]),
            claim(23, &[FILE_DOC]),
            related(40, 21, 20, RelationKind::DependsOn),
            related(41, 22, 21, RelationKind::DependsOn),
            // The reverse direction carries nothing.
            related(42, 20, 23, RelationKind::DependsOn),
        ]);
        let lineage = derive(events);
        assert!(lineage.contains_claim(id(21)));
        assert!(lineage.contains_claim(id(22)));
        assert!(!lineage.contains_claim(id(23)));
    }

    #[test]
    fn a_decision_wording_with_a_derived_premise_derives() {
        let mut events = materials();
        events.extend([
            claim(20, &[CONNECTOR_DOC]),
            claim(21, &[FILE_DOC]),
            recorded(
                60,
                id(61),
                DomainEvent::DecisionProposed(DecisionProposed {
                    schema_version: 1,
                    decision_id: id(61),
                    topic_id: id(TOPIC),
                    topic_version: 1,
                    wording: reference(62),
                    conditions: None,
                    uncertainty: None,
                    proposed_by: id(MEMBER),
                    premises: Some(vec![id(20)]),
                }),
            ),
        ]);
        let lineage = derive(events);
        assert!(lineage.contains_wording(1));
        assert!(!lineage.contains_wording(2));
    }

    #[test]
    fn a_concept_sourced_from_a_connector_material_derives_with_its_relations_and_links() {
        let source = |number: u128| {
            vec![ConceptSource::Material {
                material_id: id(number),
                version: 1,
            }]
        };
        let created = |seed: u128, concept: u64, sources: Vec<ConceptSource>| {
            recorded(
                seed,
                id(500),
                DomainEvent::Concept(ConceptEvent::ConceptCreated(ConceptCreated {
                    topic_id: id(TOPIC),
                    topic_version: 1,
                    concept,
                    meaning: 1,
                    version: 1,
                    term: reference(seed + 100),
                    text: reference(seed + 200),
                    author: id(MEMBER),
                    sources,
                })),
            )
        };
        let end = |concept: u64| MeaningEnd {
            concept,
            meaning: 1,
            version: 1,
        };
        let mut events = materials();
        events.extend([
            claim(20, &[CONNECTOR_DOC]),
            created(70, 1, source(CONNECTOR_DOC)),
            created(71, 2, source(FILE_DOC)),
            created(72, 3, Vec::new()),
            recorded(
                73,
                id(500),
                DomainEvent::Concept(ConceptEvent::RelationRecorded(RelationRecorded {
                    topic_id: id(TOPIC),
                    topic_version: 1,
                    relation: 1,
                    version: 1,
                    from: end(2),
                    to: end(1),
                    relation_type: RelationType::DependsOn,
                    condition: None,
                    author: id(MEMBER),
                    sources: Vec::new(),
                })),
            ),
            recorded(
                74,
                id(500),
                DomainEvent::Concept(ConceptEvent::RelationRecorded(RelationRecorded {
                    topic_id: id(TOPIC),
                    topic_version: 1,
                    relation: 2,
                    version: 1,
                    from: end(2),
                    to: end(3),
                    relation_type: RelationType::DependsOn,
                    condition: None,
                    author: id(MEMBER),
                    sources: Vec::new(),
                })),
            ),
            // A link of a file concept to the derived claim derives; a link
            // of a file concept to a file claim does not.
            recorded(
                75,
                id(500),
                DomainEvent::Concept(ConceptEvent::MeaningLinkRecorded(MeaningLinkRecorded {
                    topic_id: id(TOPIC),
                    topic_version: 1,
                    link_id: id(80),
                    version: 1,
                    meaning: end(2),
                    target: LinkTarget::Claim {
                        claim_id: id(20),
                        version: 1,
                    },
                    condition: None,
                    author: id(MEMBER),
                    sources: Vec::new(),
                })),
            ),
            claim(21, &[FILE_DOC]),
            recorded(
                76,
                id(500),
                DomainEvent::Concept(ConceptEvent::MeaningLinkRecorded(MeaningLinkRecorded {
                    topic_id: id(TOPIC),
                    topic_version: 1,
                    link_id: id(81),
                    version: 1,
                    meaning: end(2),
                    target: LinkTarget::Claim {
                        claim_id: id(21),
                        version: 1,
                    },
                    condition: None,
                    author: id(MEMBER),
                    sources: Vec::new(),
                })),
            ),
        ]);
        let lineage = derive(events);
        assert!(lineage.contains_concept(1));
        assert!(!lineage.contains_concept(2));
        assert!(!lineage.contains_concept(3));
        assert!(lineage.contains_relation(1));
        assert!(!lineage.contains_relation(2));
        assert!(lineage.contains_link(id(80)));
        assert!(!lineage.contains_link(id(81)));
    }

    #[test]
    fn a_topic_with_only_file_materials_derives_nothing() {
        let events = vec![
            material(FILE_DOC, false),
            claim(20, &[FILE_DOC]),
            claim(21, &[]),
            related(40, 21, 20, RelationKind::Disputes),
            related(41, 21, 20, RelationKind::DependsOn),
        ];
        let lineage = derive(events);
        assert!(lineage.is_empty());
        assert_eq!(lineage, ConnectorLineage::default());
        assert!(!lineage.contains_claim(id(20)));
        assert!(!lineage.contains_dispute(id(21), id(20)));
    }

    #[test]
    fn a_relation_pinned_to_a_connector_meaning_version_stays_derived_after_a_file_correction() {
        use ideapot_domain::concept::MeaningCorrected;
        let created = |concept: u64, number: u128| {
            recorded(
                60 + u128::from(concept),
                id(500),
                DomainEvent::Concept(ConceptEvent::ConceptCreated(ConceptCreated {
                    topic_id: id(TOPIC),
                    topic_version: 1,
                    concept,
                    meaning: 1,
                    version: 1,
                    term: reference(300 + u128::from(concept)),
                    text: reference(400 + u128::from(concept)),
                    author: id(MEMBER),
                    sources: vec![ConceptSource::Material {
                        material_id: id(number),
                        version: 1,
                    }],
                })),
            )
        };
        let end = |concept: u64, version: u64| MeaningEnd {
            concept,
            meaning: 1,
            version,
        };
        let relate = |seed: u128, relation: u64, from: MeaningEnd| {
            recorded(
                seed,
                id(500),
                DomainEvent::Concept(ConceptEvent::RelationRecorded(RelationRecorded {
                    topic_id: id(TOPIC),
                    topic_version: 1,
                    relation,
                    version: 1,
                    from,
                    to: end(2, 1),
                    relation_type: RelationType::DependsOn,
                    condition: None,
                    author: id(MEMBER),
                    sources: Vec::new(),
                })),
            )
        };
        let mut events = materials();
        events.extend([
            created(1, CONNECTOR_DOC),
            created(2, FILE_DOC),
            // Recorded against concept 1's meaning while it was connector
            // sourced, and against the file corrected version afterwards.
            relate(70, 1, end(1, 1)),
            recorded(
                71,
                id(500),
                DomainEvent::Concept(ConceptEvent::MeaningCorrected(MeaningCorrected {
                    topic_id: id(TOPIC),
                    topic_version: 1,
                    concept: 1,
                    meaning: 1,
                    previous_version: 1,
                    version: 2,
                    text: reference(450),
                    reason: reference(451),
                    author: id(MEMBER),
                    sources: vec![ConceptSource::Material {
                        material_id: id(FILE_DOC),
                        version: 1,
                    }],
                })),
            ),
            relate(72, 2, end(1, 2)),
        ]);
        let lineage = derive(events);
        assert!(
            !lineage.contains_concept(1),
            "the current meaning is a file"
        );
        assert!(lineage.contains_relation(1));
        assert!(!lineage.contains_relation(2));
    }
}
