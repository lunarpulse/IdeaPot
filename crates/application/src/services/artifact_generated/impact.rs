// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Which parts of a generated draft a recorded change reaches (entry 2).
//!
//! The result is derived on every read from ONE workbench snapshot: the
//! drafts' generation-time lineage (the invariants and client statement
//! citations each part used), the topic's invariant revisions, the client
//! relay's corrections and supersessions, and the recorded reconsiderations
//! and context causes S-09 already shows. Nothing is stored: no event, no
//! projection. S-10 and S-09 both call [`derive`], so both surfaces show the
//! same cause, draft version and part.
//!
//! A part is named only by an exact identifier path recorded at generation:
//! the invariant the part listed, the statement a claim of the part cited
//! (and the supersession chain after it), or the claim or material id a
//! lineage entry of the part carries. A recorded reconsideration of the
//! draft's official record, or any cause that reaches it without such a
//! path, is an `undetermined` part. Only changes after the draft's own
//! ledger position count; the draft is never rewritten and the lack of an
//! old lineage is never filled in.
use super::super::concept::impact::ConceptImpact;
use super::super::context_reason::{self, ContextCause};
use super::super::workbench::WorkbenchError;
use super::read::{readable_body, section_heading};
use super::{context::collect, fold_generated};
use crate::{
    ChangeCause, ChangeTarget, ContentStorePort, DomainEvent, DraftOrigin, DraftPart, DraftRecord,
    DraftSection, GeneratedArtifactKind, GeneratedArtifactState, LineageEntry, LineageSource,
    PartCauseKind, RecordedPremiseChange, Uuid, WorkbenchSnapshot,
};
use ideapot_domain::agreement::reconsideration::{Closure, ReconsiderationState};
use ideapot_domain::client_relay::{client_relay_stream_id, ClientRelayEvent};
use ideapot_wire::artifact::{
    ArtifactImpactReconsiderationStatusWire, ArtifactImpactReconsiderationWire, ArtifactImpactWire,
};
use std::collections::{BTreeMap, BTreeSet};

/// Where the sentence of an impact comes from.
#[derive(Debug, Clone, PartialEq, Eq)]
enum CauseText {
    /// Written here from numbers only.
    Fixed(String),
    /// The S-09 sentence of the context cause at this index.
    Context(usize),
}

/// A draft is identified by its kind and its number: the numbers count per
/// kind, so the number alone names a draft of every kind.
pub(crate) type DraftKey = (GeneratedArtifactKind, u64);

/// One (draft, part, cause) fact; `part` is `None` when the recorded change
/// reaches the draft but no identifier names a part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct DraftImpact {
    pub(crate) draft_kind: GeneratedArtifactKind,
    pub(crate) draft: u64,
    pub(crate) part: Option<DraftSection>,
    /// The cause's source event id; joins an S-09 row. Never leaves the
    /// application.
    pub(crate) event_id: Uuid,
    pub(crate) reconsideration: Reconsideration,
    /// The first topic version of the cause's S-09 row, when it has one.
    row: Option<u64>,
    cause: CauseText,
    /// The same cause as numbers only, for a regeneration to record.
    pub(crate) kind: PartCauseKind,
    /// The cause event's ledger position, the primary order.
    position: usize,
}

/// The fixed sentence of a cause that is told by numbers only.
pub(crate) fn cause_sentence(kind: PartCauseKind) -> String {
    match kind {
        PartCauseKind::InputsChanged => {
            "What this part consumes now differs from what it recorded.".into()
        }
        PartCauseKind::InvariantRevised {
            ordinal,
            from_version,
            to_version,
        } => format!("Invariant {ordinal} was revised: version {from_version} → {to_version}."),
        PartCauseKind::StatementCorrected {
            number,
            from_version,
            to_version,
        } => format!(
            "Client statement {number} was corrected: wording version {from_version} → {to_version}."
        ),
        PartCauseKind::StatementSuperseded {
            number,
            replacement,
        } => format!("Client statement {number} was superseded by statement {replacement}."),
        PartCauseKind::ReconsiderationChange { number } => {
            format!("A recorded change reached this part during reconsideration {number}.")
        }
        PartCauseKind::ConceptCorrected {
            concept,
            meaning,
            from_version,
            to_version,
        } => format!(
            "Concept {concept}, meaning {meaning} corrected (v{from_version} → v{to_version})."
        ),
    }
}

fn fixed(kind: PartCauseKind) -> (CauseText, PartCauseKind) {
    (CauseText::Fixed(cause_sentence(kind)), kind)
}

/// The order of a part: template order, undetermined last.
type PartKey = (bool, Option<DraftSection>);

fn part_key(part: Option<DraftSection>) -> PartKey {
    (part.is_none(), part)
}

enum RelayFact {
    Recorded { id: Uuid, supersedes: Option<u64> },
    Corrected { id: Uuid, version: u64 },
}

struct Revision {
    event_id: Uuid,
    position: usize,
    invariant: Uuid,
    /// The invariant's version after this revision.
    version: u64,
    topic_version: u64,
}

type Reconsideration = Option<(u64, ArtifactImpactReconsiderationStatusWire)>;

impl DraftImpact {
    /// The draft this impact reaches: its kind and number.
    pub(crate) fn key(&self) -> DraftKey {
        (self.draft_kind, self.draft)
    }

    /// The cause event's ledger position on the snapshot it was derived from:
    /// what a comparison with an earlier ledger position needs.
    pub(crate) fn position(&self) -> usize {
        self.position
    }

    /// The first topic version of the cause's S-09 row, when it has one.
    pub(crate) fn row(&self) -> Option<u64> {
        self.row
    }
}

/// The impacts found so far, one per (draft, part, cause event).
struct Found<'a> {
    map: BTreeMap<(DraftKey, PartKey, Uuid), DraftImpact>,
    positions: &'a BTreeMap<Uuid, usize>,
    rows: &'a BTreeMap<Uuid, u64>,
}

impl Found<'_> {
    fn add(
        &mut self,
        draft: DraftKey,
        part: Option<DraftSection>,
        event_id: Uuid,
        cause: (CauseText, PartCauseKind),
        reconsideration: Reconsideration,
    ) {
        let (cause, kind) = cause;
        let Some(&position) = self.positions.get(&event_id) else {
            return;
        };
        self.map
            .entry((draft, part_key(part), event_id))
            .and_modify(|existing| {
                existing.reconsideration = existing.reconsideration.or(reconsideration);
            })
            .or_insert(DraftImpact {
                draft_kind: draft.0,
                draft: draft.1,
                part,
                event_id,
                reconsideration,
                row: self.rows.get(&event_id).copied(),
                cause,
                kind,
                position,
            });
    }

    /// Tags every impact the draft already has from `event_id`; whether
    /// there was one.
    fn tag(&mut self, draft: DraftKey, event_id: Uuid, reconsideration: Reconsideration) -> bool {
        let mut any = false;
        for (key, existing) in &mut self.map {
            if key.0 == draft && key.2 == event_id {
                existing.reconsideration = existing.reconsideration.or(reconsideration);
                any = true;
            }
        }
        any
    }
}

fn reconsideration_status(closure: Option<&Closure>) -> ArtifactImpactReconsiderationStatusWire {
    match closure {
        None => ArtifactImpactReconsiderationStatusWire::Open,
        Some(Closure::NoChangeNeeded { .. }) => {
            ArtifactImpactReconsiderationStatusWire::NoChangeNeeded
        }
        Some(Closure::Reofficialized { .. }) => {
            ArtifactImpactReconsiderationStatusWire::Reofficialized
        }
    }
}

/// Whether the part was rendered by a renderer that records the impact
/// lineage: a regeneration always is, a whole generation is when it holds the
/// `ImpactBasis` marker.
pub(super) fn part_marked(
    generated: &GeneratedArtifactState,
    record: &DraftRecord,
    part: &DraftPart,
) -> bool {
    let rendered = if part.basis.rendered_version == record.generated.version {
        Some(record)
    } else {
        generated.draft(record.generated.kind, part.basis.rendered_version)
    };
    rendered.is_some_and(|rendered| match rendered.origin {
        DraftOrigin::Regenerated { .. } => true,
        DraftOrigin::Generated => rendered
            .generated
            .lineage
            .iter()
            .any(|entry| entry.source == LineageSource::ImpactBasis),
    })
}

/// Whether a lineage entry names the claim `id`: a claim of a part's
/// premises, conditions, assumptions or disputes, or the claim an objection
/// or a dispute is about (in `related_id`).
fn names_claim(entry: &LineageEntry, id: Uuid) -> bool {
    (matches!(
        entry.source,
        LineageSource::PremiseClaim
            | LineageSource::ClaimCondition
            | LineageSource::ConditionalClaim
            | LineageSource::Dispute
    ) && entry.source_id == Some(id))
        // An objection names its claim, a dispute the claim it disputes, in
        // `related_id`.
        || (matches!(
            entry.source,
            LineageSource::Objection | LineageSource::Dispute
        ) && entry.related_id == Some(id))
}

/// The parts of `draft` whose lineage names what `cause` changed: the claim
/// or material `id`, the invariant or client statement, or the claims an
/// active link tied to the corrected concept meaning. A draft with a part
/// from before the impact lineage (no `ImpactBasis` marker) never gets a
/// part from identifiers: it stays undetermined.
fn lineage_parts(
    generated: &GeneratedArtifactState,
    draft: &DraftRecord,
    cause: &ChangeCause,
    concept: &ConceptImpact,
) -> BTreeSet<DraftSection> {
    if !draft
        .parts
        .iter()
        .all(|part| part_marked(generated, draft, part))
    {
        return BTreeSet::new();
    }
    draft
        .parts
        .iter()
        .flat_map(|part| part.lineage.iter())
        .filter(|entry| match cause.target {
            ChangeTarget::Claim { id } => names_claim(entry, id),
            ChangeTarget::Material { id } => {
                entry.source == LineageSource::Evidence && entry.source_id == Some(id)
            }
            // An invariant a part listed and a client statement a claim of a
            // part cited are named by the exact id the lineage recorded.
            ChangeTarget::Invariant { id } => {
                entry.source == LineageSource::Invariant && entry.source_id == Some(id)
            }
            ChangeTarget::ClientStatement { id } => {
                entry.source == LineageSource::ClientCitation && entry.source_id == Some(id)
            }
            // The claims the recorded links reached just before the
            // correction (the cause names the correction's event).
            ChangeTarget::ConceptMeaning { .. } => {
                concept
                    .correction(cause.event_id)
                    .is_some_and(|correction| {
                        correction
                            .reach
                            .claims
                            .iter()
                            .any(|(claim, _)| names_claim(entry, *claim))
                    })
            }
            // Neither a decision, a participation objection nor a client
            // review response names a part by an identifier.
            ChangeTarget::Decision { .. }
            | ChangeTarget::ScopeObjection { .. }
            | ChangeTarget::ClientReview { .. } => false,
        })
        .map(|entry| entry.section)
        .collect()
}

/// Whether a cause that names parts reaches one of them without being a
/// cause of the reconsidered record: a named part rendered from another
/// official record, before the cause was recorded. Such a cause is not
/// dropped; it stays undetermined.
fn unplaced(
    record: &DraftRecord,
    named: &BTreeSet<DraftSection>,
    reconsidered: Uuid,
    cause_topic_version: u64,
) -> bool {
    record.parts.iter().any(|part| {
        named.contains(&part.section)
            && part.basis.official_event_id != reconsidered
            && cause_topic_version > part.basis.topic_version
    })
}

/// Derives every draft impact of `snapshot` for the current viewer: the
/// valid context `causes` (as the viewer reads them), the folded
/// `reconsiderations`, and the drafts of `generated`. The order is the
/// cause's ledger position, the draft number and then the part in template
/// order with the undetermined one last.
pub(crate) fn derive(
    snapshot: &WorkbenchSnapshot,
    generated: &GeneratedArtifactState,
    reconsiderations: &ReconsiderationState,
    causes: &[ContextCause],
    concept: &ConceptImpact,
) -> Vec<DraftImpact> {
    let topic = snapshot.access.facts.topic_id;
    let relay_stream = client_relay_stream_id(topic);
    let mut positions = BTreeMap::new();
    let mut version = 0_u64;
    let ordinals = super::context::invariant_ordinals(snapshot);
    let mut invariant_versions = BTreeMap::<Uuid, u64>::new();
    let mut revisions = Vec::new();
    let mut relay = Vec::new();
    let mut numbers = BTreeMap::<Uuid, u64>::new();
    let mut by_number = BTreeMap::<u64, Uuid>::new();
    for (position, record) in snapshot.events.iter().enumerate() {
        if record.header.stream_id == topic {
            version += 1;
        }
        positions.insert(record.header.event_id, position);
        match &record.event {
            DomainEvent::TopicInvariantProposed(event)
                if event.topic_id == topic && record.header.stream_id == topic =>
            {
                invariant_versions.insert(event.invariant_id, 1);
            }
            DomainEvent::TopicInvariantRevised(event)
                if event.topic_id == topic && record.header.stream_id == topic =>
            {
                let current = invariant_versions.entry(event.invariant_id).or_default();
                *current += 1;
                revisions.push(Revision {
                    event_id: record.header.event_id,
                    position,
                    invariant: event.invariant_id,
                    version: *current,
                    topic_version: version,
                });
            }
            DomainEvent::ClientRelay(event)
                if record.header.stream_id == relay_stream && event.topic_id() == topic =>
            {
                match event {
                    ClientRelayEvent::ClientStatementRecorded(recorded) => {
                        numbers.insert(recorded.statement_id, recorded.statement);
                        by_number.insert(recorded.statement, recorded.statement_id);
                        relay.push((
                            position,
                            record.header.event_id,
                            RelayFact::Recorded {
                                id: recorded.statement_id,
                                supersedes: recorded.supersedes,
                            },
                        ));
                    }
                    ClientRelayEvent::ClientStatementCorrected(corrected) => relay.push((
                        position,
                        record.header.event_id,
                        RelayFact::Corrected {
                            id: corrected.statement_id,
                            version: corrected.version,
                        },
                    )),
                    _ => {}
                }
            }
            _ => {}
        }
    }
    let rows: BTreeMap<Uuid, u64> =
        causes
            .iter()
            .fold(BTreeMap::new(), |mut rows, cause: &ContextCause| {
                rows.entry(cause.event_id())
                    .and_modify(|first: &mut u64| *first = (*first).min(cause.topic_version))
                    .or_insert(cause.topic_version);
                rows
            });

    let mut found = Found {
        map: BTreeMap::new(),
        positions: &positions,
        rows: &rows,
    };

    for record in &generated.drafts {
        let draft = &record.generated;
        let key: DraftKey = (draft.kind, draft.version);
        if !positions.contains_key(&record.event_id) {
            continue;
        }
        // Each part is judged from where it was rendered: its own draft's
        // ledger position and topic version, so a part copied from an earlier
        // draft is not rebased and a part rendered again starts over.
        let rendered_at = |part: &DraftPart| {
            generated
                .draft(draft.kind, part.basis.rendered_version)
                .and_then(|rendered| positions.get(&rendered.event_id))
                .copied()
        };

        // Invariants a part listed, revised after it was rendered.
        for part in &record.parts {
            let Some(drafted_at) = rendered_at(part) else {
                continue;
            };
            let generated_at = part.basis.topic_version;
            for entry in part
                .lineage
                .iter()
                .filter(|entry| entry.source == LineageSource::Invariant)
            {
                let (Some(invariant), Some(listed)) = (entry.source_id, entry.version) else {
                    continue;
                };
                let Some(&ordinal) = ordinals.get(&invariant) else {
                    continue;
                };
                for revision in revisions.iter().filter(|revision| {
                    revision.invariant == invariant
                        && revision.topic_version > generated_at
                        && revision.position > drafted_at
                        && revision.version > listed
                }) {
                    found.add(
                        key,
                        Some(entry.section),
                        revision.event_id,
                        fixed(PartCauseKind::InvariantRevised {
                            ordinal,
                            from_version: listed,
                            to_version: revision.version,
                        }),
                        None,
                    );
                }
            }
        }

        // Client statements a claim of a part cited, corrected or superseded
        // after the part was rendered. A correction names the cited wording
        // version; each supersession in the chain from the cited statement
        // is its own cause.
        for part in &record.parts {
            let Some(drafted_at) = rendered_at(part) else {
                continue;
            };
            for entry in part
                .lineage
                .iter()
                .filter(|entry| entry.source == LineageSource::ClientCitation)
            {
                let (Some(cited), Some(wording)) = (entry.source_id, entry.version) else {
                    continue;
                };
                if !numbers.contains_key(&cited) {
                    continue;
                }
                // The chain from the cited statement is followed over the
                // whole relay, so a replacement recorded before the part
                // still makes its own replacement a change of this citation;
                // only events after the part are impacts.
                let mut chain = BTreeSet::from([cited]);
                for (position, event_id, fact) in &relay {
                    let after = *position > drafted_at;
                    match fact {
                        RelayFact::Corrected { id, version }
                            if after
                                && chain.contains(id)
                                && (*id != cited || *version > wording) =>
                        {
                            let member = numbers.get(id).copied().unwrap_or_default();
                            let from = if *id == cited { wording } else { version - 1 };
                            found.add(
                                key,
                                Some(entry.section),
                                *event_id,
                                fixed(PartCauseKind::StatementCorrected {
                                    number: member,
                                    from_version: from,
                                    to_version: *version,
                                }),
                                None,
                            );
                        }
                        RelayFact::Recorded {
                            id,
                            supersedes: Some(earlier),
                        } if by_number
                            .get(earlier)
                            .is_some_and(|old| chain.contains(old)) =>
                        {
                            chain.insert(*id);
                            if after {
                                let replacement = numbers.get(id).copied().unwrap_or_default();
                                found.add(
                                    key,
                                    Some(entry.section),
                                    *event_id,
                                    fixed(PartCauseKind::StatementSuperseded {
                                        number: *earlier,
                                        replacement,
                                    }),
                                    None,
                                );
                            }
                        }
                        _ => {}
                    }
                }
            }
        }

        // Concept meaning corrections after the part was rendered: a part
        // whose lineage names a claim an active link tied to the earlier
        // meaning is reached; a link to the decision wording or the official
        // record the draft was rendered from reaches the draft without
        // naming a part. A draft with a part from before the impact lineage
        // is already undetermined as a whole and names no part from here.
        let all_marked = record
            .parts
            .iter()
            .all(|part| part_marked(generated, record, part));
        for correction in &concept.corrections {
            let cause = || {
                fixed(PartCauseKind::ConceptCorrected {
                    concept: correction.concept,
                    meaning: correction.meaning,
                    from_version: correction.previous_version,
                    to_version: correction.version,
                })
            };
            if all_marked {
                for part in &record.parts {
                    let Some(drafted_at) = rendered_at(part) else {
                        continue;
                    };
                    if correction.position > drafted_at
                        && part.lineage.iter().any(|entry| {
                            correction
                                .reach
                                .claims
                                .iter()
                                .any(|(claim, _)| names_claim(entry, *claim))
                        })
                    {
                        found.add(key, Some(part.section), correction.event_id, cause(), None);
                    }
                }
            }
            if record.parts.iter().any(|part| {
                rendered_at(part).is_some_and(|drafted_at| correction.position > drafted_at)
                    && (correction
                        .reach
                        .officials
                        .contains(&part.basis.official_version)
                        || correction
                            .reach
                            .wordings
                            .contains(&part.basis.wording_version))
            }) {
                found.add(key, None, correction.event_id, cause(), None);
            }
        }

        // Recorded reconsiderations of an official record a part used.
        for reconsideration in reconsiderations
            .reconsiderations
            .iter()
            .filter(|reconsideration| {
                record.parts.iter().any(|part| {
                    part.basis.official_event_id == reconsideration.opened.official_event_id
                })
            })
        {
            let end = match &reconsideration.closure {
                None => u64::MAX,
                Some(Closure::NoChangeNeeded { closed, .. }) => closed.topic_version,
                // A closing record that cannot be resolved leaves the window
                // open above: over-including a cause is safe, hiding one is not.
                Some(Closure::Reofficialized { event_id, .. }) => positions
                    .get(event_id)
                    .and_then(|position| match &snapshot.events[*position].event {
                        DomainEvent::DecisionOfficialized(official) => Some(official.topic_version),
                        _ => None,
                    })
                    .unwrap_or(u64::MAX),
            };
            let status = reconsideration_status(reconsideration.closure.as_ref());
            let number = reconsideration.opened.reconsideration;
            let tag = Some((number, status));
            // The parts of the reconsidered record, each from its own basis.
            let used: Vec<&DraftPart> = record
                .parts
                .iter()
                .filter(|part| {
                    part.basis.official_event_id == reconsideration.opened.official_event_id
                })
                .collect();
            let since_of = |part: &DraftPart| {
                reconsideration
                    .opened
                    .agreed_topic_version
                    .max(part.basis.topic_version)
            };
            // With no part named, the oldest part of the record bounds it.
            let any_since = used
                .iter()
                .map(|part| since_of(part))
                .min()
                .unwrap_or(u64::MAX);
            for (index, cause) in causes.iter().enumerate() {
                if !cause.valid() || cause.topic_version <= any_since || cause.topic_version > end {
                    continue;
                }
                let event_id = cause.event_id();
                // Already named by an identifier path above: only tag it.
                if found.tag(key, event_id, tag) {
                    continue;
                }
                let named = lineage_parts(generated, record, cause.cause(), concept);
                let text = (
                    CauseText::Context(index),
                    PartCauseKind::ReconsiderationChange { number },
                );
                if named.is_empty() {
                    found.add(key, None, event_id, text, tag);
                } else {
                    for part in used
                        .iter()
                        .filter(|part| named.contains(&part.section))
                        .filter(|part| cause.topic_version > since_of(part))
                    {
                        found.add(key, Some(part.section), event_id, text.clone(), tag);
                    }
                    // A named part rendered from another official record is
                    // not this reconsideration's: a cause recorded after it
                    // was rendered still cannot be placed, so it is not
                    // dropped but left undetermined.
                    if unplaced(
                        record,
                        &named,
                        reconsideration.opened.official_event_id,
                        cause.topic_version,
                    ) {
                        found.add(key, None, event_id, text, tag);
                    }
                }
            }
        }
    }
    let mut impacts: Vec<_> = found.map.into_values().collect();
    impacts.sort_by_key(|impact| (impact.position, impact.key(), part_key(impact.part)));
    impacts
}

/// The wire rows of `impacts`, with the S-09 sentence of each context cause
/// and the draft each reaches.
pub(crate) async fn wire_rows(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    generated: &GeneratedArtifactState,
    causes: &[ContextCause],
    impacts: &[DraftImpact],
) -> Result<Vec<(Uuid, DraftKey, ArtifactImpactWire)>, WorkbenchError> {
    let wanted: Vec<usize> = impacts
        .iter()
        .filter_map(|impact| match impact.cause {
            CauseText::Context(index) => Some(index),
            CauseText::Fixed(_) => None,
        })
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let subset: Vec<&ContextCause> = wanted.iter().map(|index| &causes[*index]).collect();
    let texts = context_reason::reasons_of(viewer, snapshot, content, &subset).await?;
    let sentence: BTreeMap<usize, &String> = wanted.iter().copied().zip(&texts).collect();
    let by_version: BTreeMap<DraftKey, &DraftRecord> = generated
        .drafts
        .iter()
        .map(|record| ((record.generated.kind, record.generated.version), record))
        .collect();
    let mut rows = Vec::with_capacity(impacts.len());
    for impact in impacts {
        let Some(record) = by_version.get(&impact.key()) else {
            continue;
        };
        let cause = match &impact.cause {
            CauseText::Fixed(text) => text.clone(),
            CauseText::Context(index) => sentence
                .get(index)
                .map(|text| (*text).clone())
                .unwrap_or_else(|| context_reason::GENERIC_REASON.into()),
        };
        rows.push((
            impact.event_id,
            impact.key(),
            ArtifactImpactWire {
                kind: super::kind::label(impact.draft_kind).into(),
                draft_version: impact.draft,
                official_version: record.generated.official_version,
                generated_topic_version: record.generated.generated_topic_version,
                current_topic_version: snapshot.access.facts.version,
                part: impact.part.map(|part| section_heading(part).to_owned()),
                reconsideration: impact
                    .reconsideration
                    .map(|(number, status)| ArtifactImpactReconsiderationWire { number, status }),
                cause,
                change_topic_version: impact.row,
            },
        ));
    }
    Ok(rows)
}

/// What S-09 shows of the generated drafts: the impacts of every readable
/// draft with the source event id that joins each to an S-09 row, and whether
/// the assessment failed. A draft whose source or stored text can no longer be
/// read contributes nothing, as on S-10. A failure never reads as "none": it
/// is `unavailable`, and S-09's own rows never depend on the generated stream.
#[derive(Debug, Default)]
pub(crate) struct ReviewDrafts {
    pub(crate) rows: Vec<(Uuid, ArtifactImpactWire)>,
    pub(crate) unavailable: bool,
}

pub(crate) async fn for_review(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    premises: &[RecordedPremiseChange],
    reconsiderations: &ReconsiderationState,
    concept: &ConceptImpact,
) -> ReviewDrafts {
    let unavailable = ReviewDrafts {
        rows: Vec::new(),
        unavailable: true,
    };
    let Ok(generated) = fold_generated(snapshot) else {
        return unavailable;
    };
    if generated.drafts.is_empty() {
        return ReviewDrafts::default();
    }
    let causes = context_reason::causes_since(viewer, snapshot, premises, 0, None);
    let impacts = derive(snapshot, &generated, reconsiderations, &causes, concept);
    if impacts.is_empty() {
        return ReviewDrafts::default();
    }
    let Ok(current) = super::super::official::current_official(snapshot) else {
        return unavailable;
    };
    let Ok(collected) = current
        .as_ref()
        .map(|current| collect(snapshot, viewer, current))
        .transpose()
    else {
        return unavailable;
    };
    let mut readable = BTreeSet::new();
    for record in &generated.drafts {
        let key: DraftKey = (record.generated.kind, record.generated.version);
        if impacts.iter().any(|impact| impact.key() == key)
            && readable_body(content, record, collected.as_ref())
                .await
                .is_some()
        {
            readable.insert(key);
        }
    }
    let impacts: Vec<_> = impacts
        .into_iter()
        .filter(|impact| readable.contains(&impact.key()))
        .collect();
    match wire_rows(viewer, snapshot, content, &generated, &causes, &impacts).await {
        Ok(rows) => ReviewDrafts {
            rows: rows
                .into_iter()
                .map(|(event_id, _, wire)| (event_id, wire))
                .collect(),
            unavailable: false,
        },
        Err(_) => unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        canonicalize, Actor, ActorKind, ContentRef, EventHeader, LedgerPosition, LineageEntry,
        RecordedDomainEvent, TopicAccessFacts, TopicAccessSnapshot,
    };
    use ideapot_domain::agreement::reconsideration::{
        ReconsiderationClosed, ReconsiderationOpened, ReconsiderationRecord,
    };
    use ideapot_domain::artifact::generated::{
        evolve, generated_artifact_stream_id, DraftGenerated, GeneratedArtifactEvent,
        GeneratedArtifactKind,
    };
    use ideapot_domain::client_relay::{
        revision_cause, ClientChannel, ClientStatementCorrected, ClientStatementKind,
    };
    use ideapot_domain::topic::{
        TopicContextAdvanced, TopicInvariantProposed, TopicInvariantRevised, TopicOpened,
    };

    const TOPIC: u128 = 1;
    const VIEWER: u128 = 2;
    const OFFICIAL: u128 = 900;
    const S1: u128 = 41;
    const S7: u128 = 47;

    fn id(n: u128) -> Uuid {
        Uuid::from_u128(n)
    }

    fn reference(n: u128) -> ContentRef {
        ContentRef {
            content_id: id(n),
            version: 1,
        }
    }

    fn recorded(event_id: u128, stream: Uuid, event: DomainEvent) -> RecordedDomainEvent {
        RecordedDomainEvent {
            header: EventHeader {
                schema_version: 1,
                event_id: id(event_id),
                causation_id: id(90),
                correlation_id: id(90),
                actor: Actor {
                    kind: ActorKind::Human,
                    id: id(VIEWER).to_string(),
                },
                recorded_at: 100,
                stream_id: stream,
                payload: canonicalize(&event),
            },
            event,
        }
    }

    fn topic_event(event_id: u128, event: DomainEvent) -> RecordedDomainEvent {
        recorded(event_id, id(TOPIC), event)
    }

    fn opened() -> RecordedDomainEvent {
        topic_event(
            10,
            DomainEvent::TopicOpened(TopicOpened {
                schema_version: 1,
                topic_id: id(TOPIC),
                owner_id: id(VIEWER),
                title: reference(80),
                purpose: reference(81),
            }),
        )
    }

    fn relay(event_id: u128, event: ClientRelayEvent) -> RecordedDomainEvent {
        recorded(
            event_id,
            client_relay_stream_id(id(TOPIC)),
            DomainEvent::ClientRelay(event),
        )
    }

    fn statement(
        event_id: u128,
        number: u64,
        statement: u128,
        supersedes: Option<u64>,
    ) -> RecordedDomainEvent {
        relay(
            event_id,
            ClientRelayEvent::ClientStatementRecorded(
                ideapot_domain::client_relay::ClientStatementRecorded {
                    statement: number,
                    statement_id: id(statement),
                    topic_id: id(TOPIC),
                    topic_version: 1,
                    kind: ClientStatementKind::Opinion,
                    quote: reference(50),
                    speaker: reference(51),
                    channel: ClientChannel::Meeting,
                    source_time_micros: 0,
                    recorder: id(VIEWER),
                    changes: None,
                    supersedes,
                },
            ),
        )
    }

    fn corrected(
        event_id: u128,
        number: u64,
        statement: u128,
        version: u64,
    ) -> RecordedDomainEvent {
        relay(
            event_id,
            ClientRelayEvent::ClientStatementCorrected(ClientStatementCorrected {
                statement: number,
                statement_id: id(statement),
                topic_id: id(TOPIC),
                topic_version: 1,
                version,
                quote: reference(52),
                speaker: reference(53),
                channel: ClientChannel::Call,
                source_time_micros: 0,
                reason: reference(54),
                corrected_by: id(VIEWER),
            }),
        )
    }

    fn entry(section: DraftSection, source: LineageSource) -> LineageEntry {
        LineageEntry {
            section,
            source,
            event_id: id(OFFICIAL),
            content: None,
            source_id: None,
            related_id: None,
            version: None,
            state: None,
            member: None,
            statement: None,
        }
    }

    fn citation(section: DraftSection, statement: u128, claim: u128, version: u64) -> LineageEntry {
        LineageEntry {
            source_id: Some(id(statement)),
            related_id: Some(id(claim)),
            version: Some(version),
            ..entry(section, LineageSource::ClientCitation)
        }
    }

    fn draft_event(
        generated_topic_version: u64,
        lineage: Vec<LineageEntry>,
    ) -> RecordedDomainEvent {
        let mut lineage = lineage;
        lineage.insert(
            0,
            LineageEntry {
                content: Some(reference(1)),
                version: Some(1),
                ..entry(
                    DraftSection::OfficialDecision,
                    LineageSource::OfficialWording,
                )
            },
        );
        recorded(
            700,
            generated_artifact_stream_id(id(TOPIC)),
            DomainEvent::GeneratedArtifact(GeneratedArtifactEvent::DraftGenerated(
                DraftGenerated {
                    topic_id: id(TOPIC),
                    version: 1,
                    kind: GeneratedArtifactKind::Prd,
                    generated_by: id(VIEWER),
                    generated_topic_version,
                    official_event_id: id(OFFICIAL),
                    official_version: 1,
                    wording_version: 1,
                    official_topic_version: 1,
                    body: reference(2),
                    lineage,
                },
            )),
        )
    }

    fn snapshot(events: Vec<RecordedDomainEvent>) -> WorkbenchSnapshot {
        let version = events
            .iter()
            .filter(|record| record.header.stream_id == id(TOPIC))
            .count() as u64;
        WorkbenchSnapshot {
            access: TopicAccessSnapshot {
                facts: TopicAccessFacts {
                    topic_id: id(TOPIC),
                    members: BTreeSet::from([id(VIEWER)]),
                    related: BTreeSet::new(),
                    version,
                },
                authorization_position: LedgerPosition(1),
            },
            events,
            handles: BTreeMap::new(),
            artifact_streams: BTreeMap::new(),
        }
    }

    fn state_of(snapshot: &WorkbenchSnapshot) -> GeneratedArtifactState {
        let mut state = GeneratedArtifactState::default();
        for record in &snapshot.events {
            if let DomainEvent::GeneratedArtifact(event) = &record.event {
                evolve(&mut state, record.header.event_id, event).expect("the draft folds");
            }
        }
        state
    }

    fn derived(
        snapshot: &WorkbenchSnapshot,
        reconsiderations: &ReconsiderationState,
    ) -> Vec<DraftImpact> {
        let causes = context_reason::causes_since(id(VIEWER), snapshot, &[], 0, None);
        derive(
            snapshot,
            &state_of(snapshot),
            reconsiderations,
            &causes,
            &ConceptImpact::default(),
        )
    }

    fn texts(impacts: &[DraftImpact]) -> Vec<(Option<DraftSection>, String)> {
        impacts
            .iter()
            .map(|impact| {
                (
                    impact.part,
                    match &impact.cause {
                        CauseText::Fixed(text) => text.clone(),
                        CauseText::Context(_) => "context".into(),
                    },
                )
            })
            .collect()
    }

    /// With `before`, the draft is generated after every change below.
    ///
    /// Statement 1 and the uncited statement 7 are recorded; the draft cites
    /// statement 1 at wording version 1 for claim 30 (premise) and claim 31
    /// (open dissent), and statement 7 is cited by nothing. Then statement 1
    /// is corrected, statement 2 supersedes it, statement 3 supersedes
    /// statement 2 and statement 7 is corrected.
    fn cited_statements(before: bool) -> WorkbenchSnapshot {
        let mut events = vec![
            opened(),
            statement(20, 1, S1, None),
            statement(21, 7, S7, None),
        ];
        let draft = draft_event(
            1,
            vec![
                entry(
                    DraftSection::PremisesAndEvidence,
                    LineageSource::ImpactBasis,
                ),
                citation(DraftSection::PremisesAndEvidence, S1, 30, 1),
                citation(DraftSection::OpenDissent, S1, 31, 1),
            ],
        );
        if !before {
            events.push(draft.clone());
        }
        events.extend([
            corrected(22, 1, S1, 2),
            statement(23, 2, 42, Some(1)),
            statement(24, 3, 43, Some(2)),
            corrected(25, 7, S7, 2),
        ]);
        if before {
            events.push(draft);
        }
        snapshot(events)
    }

    #[test]
    fn a_correction_and_every_supersession_step_reach_only_the_parts_that_cited_the_statement() {
        let snapshot = cited_statements(false);
        let impacts = derived(&snapshot, &ReconsiderationState::default());
        let premises = Some(DraftSection::PremisesAndEvidence);
        let dissent = Some(DraftSection::OpenDissent);
        assert_eq!(
            texts(&impacts),
            [
                (
                    premises,
                    "Client statement 1 was corrected: wording version 1 → 2.".into()
                ),
                (
                    dissent,
                    "Client statement 1 was corrected: wording version 1 → 2.".into()
                ),
                (
                    premises,
                    "Client statement 1 was superseded by statement 2.".into()
                ),
                (
                    dissent,
                    "Client statement 1 was superseded by statement 2.".into()
                ),
                (
                    premises,
                    "Client statement 2 was superseded by statement 3.".into()
                ),
                (
                    dissent,
                    "Client statement 2 was superseded by statement 3.".into()
                ),
            ],
            "statement 7 is cited by nothing and statement 3's number is its own"
        );
        assert!(impacts.iter().all(|impact| impact.draft == 1
            && impact.reconsideration.is_none()
            && impact.row.is_none()));
        let events: BTreeSet<_> = impacts.iter().map(|impact| impact.event_id).collect();
        assert_eq!(events, BTreeSet::from([id(22), id(23), id(24)]));
    }

    #[test]
    fn a_change_before_the_draft_is_not_an_impact() {
        let snapshot = cited_statements(true);
        assert!(derived(&snapshot, &ReconsiderationState::default()).is_empty());
    }

    #[test]
    fn a_draft_without_the_impact_lineage_gets_no_citation_impact() {
        let mut events = cited_statements(false).events;
        let at = events
            .iter()
            .position(|record| record.header.event_id == id(700))
            .unwrap();
        events[at] = draft_event(1, Vec::new());
        let snapshot = snapshot(events);
        assert!(derived(&snapshot, &ReconsiderationState::default()).is_empty());
    }

    #[test]
    fn a_correction_with_an_s09_carrier_names_its_row_and_one_without_has_none() {
        let mut events = cited_statements(false).events;
        let at = events
            .iter()
            .position(|record| record.header.event_id == id(22))
            .unwrap();
        events.insert(
            at + 1,
            topic_event(
                26,
                DomainEvent::TopicContextAdvanced(TopicContextAdvanced {
                    schema_version: 1,
                    topic_id: id(TOPIC),
                    material_id: None,
                    material_version: None,
                    cause: Some(revision_cause(id(22), id(S1))),
                    advanced_by: id(VIEWER),
                }),
            ),
        );
        let snapshot = snapshot(events);
        let impacts = derived(&snapshot, &ReconsiderationState::default());
        let rows: Vec<_> = impacts
            .iter()
            .map(|impact| (impact.event_id, impact.row))
            .collect();
        // The carrier is the topic's second event: its S-09 row is Topic v2.
        assert_eq!(rows[0], (id(22), Some(2)));
        assert_eq!(rows[1], (id(22), Some(2)));
        assert!(rows[2..].iter().all(|(_, row)| row.is_none()));
    }

    fn invariant(event_id: u128, version_after: u64, revised: bool) -> RecordedDomainEvent {
        let (statement, source, applicability) = (
            reference(60 + u128::from(version_after as u32)),
            reference(70),
            reference(71),
        );
        topic_event(
            event_id,
            if revised {
                DomainEvent::TopicInvariantRevised(TopicInvariantRevised {
                    schema_version: 1,
                    topic_id: id(TOPIC),
                    invariant_id: id(61),
                    statement,
                    source,
                    applicability,
                    reason: reference(72),
                    revised_by: id(VIEWER),
                })
            } else {
                DomainEvent::TopicInvariantProposed(TopicInvariantProposed {
                    schema_version: 1,
                    topic_id: id(TOPIC),
                    invariant_id: id(61),
                    statement,
                    source,
                    applicability,
                    proposed_by: id(VIEWER),
                })
            },
        )
    }

    fn reconsideration(
        agreed_topic_version: u64,
        closure: Option<Closure>,
    ) -> ReconsiderationState {
        ReconsiderationState {
            agreed: None,
            reconsiderations: vec![ReconsiderationRecord {
                opened_event_id: id(800),
                opened: ReconsiderationOpened {
                    reconsideration: 1,
                    topic_id: id(TOPIC),
                    decision_id: id(801),
                    official_version: 1,
                    official_event_id: id(OFFICIAL),
                    agreed_topic_version,
                    topic_version: agreed_topic_version + 1,
                    causes: Vec::new(),
                },
                confirmations: Vec::new(),
                closure,
            }],
        }
    }

    /// Invariant 1 is proposed (Topic v2) and revised (v3) before the draft,
    /// which lists it at version 2 and is generated at Topic v3; it is
    /// revised again at v4 and v5.
    fn revised_invariant() -> WorkbenchSnapshot {
        let mut lineage = vec![entry(
            DraftSection::PremisesAndEvidence,
            LineageSource::ImpactBasis,
        )];
        lineage.push(LineageEntry {
            content: Some(reference(62)),
            source_id: Some(id(61)),
            version: Some(2),
            ..entry(DraftSection::PremisesAndEvidence, LineageSource::Invariant)
        });
        snapshot(vec![
            opened(),
            invariant(11, 1, false),
            invariant(12, 2, true),
            draft_event(3, lineage),
            invariant(13, 3, true),
            invariant(14, 4, true),
        ])
    }

    #[test]
    fn only_revisions_after_the_draft_reach_the_part_the_invariant_was_listed_in() {
        let impacts = derived(&revised_invariant(), &ReconsiderationState::default());
        assert_eq!(
            texts(&impacts),
            [
                (
                    Some(DraftSection::PremisesAndEvidence),
                    "Invariant 1 was revised: version 2 → 3.".into()
                ),
                (
                    Some(DraftSection::PremisesAndEvidence),
                    "Invariant 1 was revised: version 2 → 4.".into()
                ),
            ]
        );
        // The row is the revision's own Topic version.
        assert_eq!(
            impacts.iter().map(|impact| impact.row).collect::<Vec<_>>(),
            [Some(4), Some(5)]
        );
    }

    #[test]
    fn a_reconsideration_tags_its_window_and_closing_it_does_not_clear_or_extend_it() {
        let snapshot = revised_invariant();
        let closed = Closure::NoChangeNeeded {
            event_id: id(802),
            closed: ReconsiderationClosed {
                reconsideration: 1,
                topic_id: id(TOPIC),
                topic_version: 4,
                confirmations: Vec::new(),
            },
        };
        let open = derived(&snapshot, &reconsideration(1, None));
        assert_eq!(
            open.iter()
                .map(|impact| impact.reconsideration)
                .collect::<Vec<_>>(),
            [
                Some((1, ArtifactImpactReconsiderationStatusWire::Open)),
                Some((1, ArtifactImpactReconsiderationStatusWire::Open))
            ]
        );
        let after_close = derived(&snapshot, &reconsideration(1, Some(closed)));
        assert_eq!(
            after_close
                .iter()
                .map(|impact| impact.reconsideration)
                .collect::<Vec<_>>(),
            [
                Some((1, ArtifactImpactReconsiderationStatusWire::NoChangeNeeded)),
                None
            ],
            "the closed window ends at its closing topic version"
        );
        // The reconsideration of another official record never tags.
        let mut other = reconsideration(1, None);
        other.reconsiderations[0].opened.official_event_id = id(901);
        assert!(derived(&snapshot, &other)
            .iter()
            .all(|impact| impact.reconsideration.is_none()));
        // The revision before the draft is never counted, even though the
        // reconsideration window began before it.
        assert!(open.iter().all(|impact| impact.event_id != id(12)));
    }

    #[test]
    fn a_cause_only_a_reconsideration_reaches_is_undetermined_and_a_single_line() {
        // Invariant 2 is not in the draft: its revision (v5 here) after the
        // draft but inside the open reconsideration is the draft's
        // undetermined cause, once, with the reconsideration's number.
        let mut events = revised_invariant().events;
        events.push(topic_event(
            15,
            DomainEvent::TopicInvariantProposed(TopicInvariantProposed {
                schema_version: 1,
                topic_id: id(TOPIC),
                invariant_id: id(66),
                statement: reference(63),
                source: reference(70),
                applicability: reference(71),
                proposed_by: id(VIEWER),
            }),
        ));
        events.push(topic_event(
            16,
            DomainEvent::TopicInvariantRevised(TopicInvariantRevised {
                schema_version: 1,
                topic_id: id(TOPIC),
                invariant_id: id(66),
                statement: reference(64),
                source: reference(70),
                applicability: reference(71),
                reason: reference(72),
                revised_by: id(VIEWER),
            }),
        ));
        let snapshot = snapshot(events);
        let impacts = derived(&snapshot, &reconsideration(1, None));
        let undetermined: Vec<_> = impacts
            .iter()
            .filter(|impact| impact.part.is_none())
            .collect();
        assert_eq!(undetermined.len(), 1);
        assert_eq!(undetermined[0].event_id, id(16));
        assert_eq!(
            undetermined[0].reconsideration,
            Some((1, ArtifactImpactReconsiderationStatusWire::Open))
        );
        assert_eq!(
            impacts
                .iter()
                .filter(|impact| impact.part.is_some())
                .count(),
            2
        );
        // Without the reconsideration nothing reaches the draft's official
        // record, so the unrelated revision is no impact.
        assert!(derived(&snapshot, &ReconsiderationState::default())
            .iter()
            .all(|impact| impact.part.is_some()));
    }

    fn marked() -> LineageEntry {
        entry(
            DraftSection::PremisesAndEvidence,
            LineageSource::ImpactBasis,
        )
    }

    /// Statement 1 was replaced by 2 before the draft, which cites statement 1.
    fn replaced_before_the_draft() -> Vec<RecordedDomainEvent> {
        vec![
            opened(),
            statement(20, 1, S1, None),
            statement(21, 2, 42, Some(1)),
            draft_event(
                1,
                vec![marked(), citation(DraftSection::OpenDissent, S1, 31, 1)],
            ),
        ]
    }

    #[test]
    fn a_supersession_before_the_draft_still_places_a_later_one_in_the_chain() {
        let mut events = replaced_before_the_draft();
        events.push(statement(22, 3, 43, Some(2)));
        let impacts = derived(&snapshot(events), &ReconsiderationState::default());
        assert_eq!(
            texts(&impacts),
            [(
                Some(DraftSection::OpenDissent),
                "Client statement 2 was superseded by statement 3.".into()
            )],
            "the 1 → 2 link predates the draft and is not an impact itself"
        );
    }

    #[test]
    fn a_correction_of_a_replacement_or_of_the_superseded_original_is_an_impact() {
        let mut events = replaced_before_the_draft();
        events.extend([corrected(22, 2, 42, 2), corrected(23, 1, S1, 2)]);
        let impacts = derived(&snapshot(events), &ReconsiderationState::default());
        assert_eq!(
            texts(&impacts),
            [
                (
                    Some(DraftSection::OpenDissent),
                    "Client statement 2 was corrected: wording version 1 → 2.".into()
                ),
                (
                    Some(DraftSection::OpenDissent),
                    "Client statement 1 was corrected: wording version 1 → 2.".into()
                ),
            ]
        );
        // A statement outside the chain is never an impact.
        let mut events = replaced_before_the_draft();
        events.extend([statement(22, 3, 44, None), corrected(23, 3, 44, 2)]);
        assert!(derived(&snapshot(events), &ReconsiderationState::default()).is_empty());
    }

    #[test]
    fn one_claim_cited_in_two_parts_reaches_each_part_once() {
        let events = vec![
            opened(),
            statement(20, 1, S1, None),
            draft_event(
                1,
                vec![
                    marked(),
                    citation(DraftSection::PremisesAndEvidence, S1, 30, 1),
                    citation(DraftSection::OpenDissent, S1, 30, 1),
                ],
            ),
            corrected(21, 1, S1, 2),
        ];
        let impacts = derived(&snapshot(events), &ReconsiderationState::default());
        assert_eq!(
            impacts.iter().map(|impact| impact.part).collect::<Vec<_>>(),
            [
                Some(DraftSection::PremisesAndEvidence),
                Some(DraftSection::OpenDissent)
            ]
        );
        assert_eq!(
            impacts
                .iter()
                .map(|impact| impact.event_id)
                .collect::<BTreeSet<_>>()
                .len(),
            1,
            "one cause, one line per part"
        );
    }

    fn record_of(lineage: Vec<LineageEntry>) -> DraftRecord {
        let snapshot = snapshot(vec![opened(), draft_event(1, lineage)]);
        state_of(&snapshot).drafts.remove(0)
    }

    fn lineage_parts_of(record: &DraftRecord, target: ChangeTarget) -> BTreeSet<DraftSection> {
        lineage_parts(
            &GeneratedArtifactState::default(),
            record,
            &ChangeCause {
                kind: crate::ChangeCauseKind::ClaimCorrected,
                target,
                event_id: id(999),
            },
            &ConceptImpact::default(),
        )
    }

    #[test]
    fn a_dispute_is_reached_through_the_claim_it_disputes_and_unmarked_drafts_name_no_part() {
        let dispute = LineageEntry {
            source_id: Some(id(30)),
            related_id: Some(id(31)),
            ..entry(DraftSection::OpenDissent, LineageSource::Dispute)
        };
        let record = record_of(vec![marked(), dispute.clone()]);
        for claim in [30, 31] {
            assert_eq!(
                lineage_parts_of(&record, ChangeTarget::Claim { id: id(claim) }),
                BTreeSet::from([DraftSection::OpenDissent]),
                "claim {claim}"
            );
        }
        assert!(lineage_parts_of(&record, ChangeTarget::Claim { id: id(32) }).is_empty());
        // Without the marker the same lineage proves nothing.
        let unmarked = record_of(vec![dispute]);
        assert!(lineage_parts_of(&unmarked, ChangeTarget::Claim { id: id(30) }).is_empty());
        assert!(lineage_parts_of(&unmarked, ChangeTarget::Claim { id: id(31) }).is_empty());
    }

    fn official_record(event_id: u128, topic_version: u64) -> RecordedDomainEvent {
        recorded(
            event_id,
            id(950),
            DomainEvent::DecisionOfficialized(ideapot_domain::agreement::DecisionOfficialized {
                schema_version: 1,
                official_version: 2,
                decision_id: id(951),
                topic_id: id(TOPIC),
                wording_version: 1,
                topic_version,
                wording: reference(3),
                conditions: None,
                uncertainty: None,
                agreements: Vec::new(),
                officialized_by: id(VIEWER),
            }),
        )
    }

    fn reofficialized(event_id: u128) -> Closure {
        Closure::Reofficialized {
            official_version: 2,
            event_id: id(event_id),
        }
    }

    fn tags(impacts: &[DraftImpact]) -> Vec<Option<ArtifactImpactReconsiderationStatusWire>> {
        impacts
            .iter()
            .map(|impact| impact.reconsideration.map(|(_, status)| status))
            .collect()
    }

    #[test]
    fn a_reofficialized_window_ends_at_the_closing_record_and_an_unresolved_one_stays_open() {
        let mut events = revised_invariant().events;
        // The closing record lands at Topic v4: the revision at v5 is outside.
        events.insert(5, official_record(960, 4));
        let closed = derived(
            &snapshot(events.clone()),
            &reconsideration(1, Some(reofficialized(960))),
        );
        assert_eq!(
            tags(&closed),
            [
                Some(ArtifactImpactReconsiderationStatusWire::Reofficialized),
                None
            ]
        );
        // A closing record that is not in the snapshot does not collapse the
        // window: both causes keep the number.
        let unresolved = derived(
            &snapshot(events),
            &reconsideration(1, Some(reofficialized(961))),
        );
        assert_eq!(
            tags(&unresolved),
            [
                Some(ArtifactImpactReconsiderationStatusWire::Reofficialized),
                Some(ArtifactImpactReconsiderationStatusWire::Reofficialized)
            ]
        );
    }

    #[test]
    fn a_named_part_of_another_official_record_is_not_dropped_when_the_cause_is_after_it() {
        let draft = |official: u128, topic_version: u64| {
            let mut record = record_of(vec![marked()]);
            for part in &mut record.parts {
                part.basis.official_event_id = id(official);
                part.basis.topic_version = topic_version;
            }
            record
        };
        let named = BTreeSet::from([DraftSection::PremisesAndEvidence]);
        // The part was rendered from the reconsidered record: its own window
        // places the cause.
        assert!(!unplaced(&draft(OFFICIAL, 3), &named, id(OFFICIAL), 9));
        // Rendered from another official record before the cause: unplaced.
        assert!(unplaced(&draft(951, 3), &named, id(OFFICIAL), 9));
        // Rendered from another official record after the cause: the cause
        // is behind the part and is rightly not its impact.
        assert!(!unplaced(&draft(951, 9), &named, id(OFFICIAL), 9));
        assert!(!unplaced(&draft(951, 3), &BTreeSet::new(), id(OFFICIAL), 9));
    }
}
