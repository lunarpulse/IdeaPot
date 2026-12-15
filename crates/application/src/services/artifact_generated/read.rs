// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::super::concept::impact::ConceptImpact;
use super::super::official::current_official;
use super::super::reconsideration::fold_reconsiderations;
use super::super::workbench::{objection_status_label, state_label, WorkbenchError};
use super::super::{context_reason, member_name, premise, recheck_topic_access};
use super::context::{collect, Collected};
use super::fold_generated;
use super::impact::{cause_sentence, derive, wire_rows, DraftImpact, DraftKey};
use super::judge::{judge, parts_current, Judgement};
use super::kind::label;
use super::render::split_draft;
use crate::{
    AccessReadPort, AccessService, ClockPort, ContentRef, ContentStorePort, DraftOrigin,
    DraftRecord, DraftSection, GeneratedArtifactKind, GeneratedArtifactState, LedgerPosition,
    LineageEntry, LineageSource, LineageState, OmissionKind, Uuid, WorkbenchReadPort,
    WorkbenchSnapshot,
};
use ideapot_wire::artifact::{
    ArtifactDraftWire, ArtifactImpactWire, ArtifactLineageWire, ArtifactMarkWire,
    ArtifactOfficialWire, ArtifactPartBasisWire, ArtifactPartDiffWire, ArtifactPendingPartWire,
    ArtifactPendingWire, ArtifactSectionWire, ArtifactStatusWire, ArtifactUpdateWire,
    ArtifactsWire, DraftStandingWire,
};
use std::collections::BTreeMap;
use std::sync::Arc;

/// The template heading of a section.
pub(crate) fn section_heading(section: DraftSection) -> &'static str {
    match section {
        DraftSection::OfficialDecision => "Official decision",
        DraftSection::ConditionsAndUncertainty => "Conditions and uncertainty",
        DraftSection::PremisesAndEvidence => "Premises and evidence",
        DraftSection::OpenDissent => "Open dissent and unresolved points",
        DraftSection::Unconfirmed => "Unconfirmed",
    }
}

pub(super) fn source_label(source: LineageSource) -> &'static str {
    match source {
        LineageSource::OfficialWording => "Official wording",
        LineageSource::OfficialConditions => "Official conditions",
        LineageSource::OfficialUncertainty => "Official uncertainty",
        LineageSource::OfficialAgreement => "Agreed to the official wording",
        LineageSource::OfficializedBy => "Officialized",
        LineageSource::PremiseClaim => "Premise claim",
        LineageSource::ClaimCondition => "Claim condition",
        LineageSource::Evidence => "Evidence",
        LineageSource::ConditionalClaim => "Conditional claim",
        LineageSource::Objection => "Objection",
        LineageSource::Dispute => "Dispute",
        LineageSource::Omission => "Partial perspectives omitted",
        LineageSource::Invariant => "Invariant",
        LineageSource::ClientCitation => "Client statement cited by a claim (not verified)",
        // The marker is not an input; sections never list it.
        LineageSource::ImpactBasis => "Impact lineage",
    }
}

pub(super) fn state_text(state: LineageState) -> String {
    match state {
        LineageState::Epistemic(state) => state_label(state).into(),
        LineageState::Objection(status) => match status {
            crate::ObjectionStatus::Reviewing => "Under review".into(),
            // Only unresolved or under-review objections are ever recorded.
            _ => objection_status_label(status).into(),
        },
        LineageState::Premise { state, .. } => state_label(state).into(),
        LineageState::Unresolved => "Unresolved".into(),
        LineageState::Unconfirmed => "Unconfirmed".into(),
        LineageState::Omitted { kind, count } => {
            let what = match kind {
                OmissionKind::PremiseChain => "premise chain",
                OmissionKind::OpenPoints => "open points",
                OmissionKind::Evidence => "premise evidence",
                OmissionKind::Invariants => "invariants",
                OmissionKind::Citations => "client statement citations",
            };
            if count == 0 {
                format!("Partial perspectives omitted: {what} (count not known)")
            } else {
                format!("Partial perspectives omitted: {what} ({count})")
            }
        }
    }
}

fn lineage_wire(snapshot: &WorkbenchSnapshot, entry: &LineageEntry) -> ArtifactLineageWire {
    ArtifactLineageWire {
        source: source_label(entry.source).into(),
        state: entry.state.map(state_text),
        version: entry.version,
        member: entry.member.map(|member| member_name(snapshot, member)),
    }
}

fn sections_wire(snapshot: &WorkbenchSnapshot, record: &DraftRecord) -> Vec<ArtifactSectionWire> {
    record
        .parts
        .iter()
        .map(|part| ArtifactSectionWire {
            heading: section_heading(part.section).into(),
            basis: ArtifactPartBasisWire {
                rendered_version: part.basis.rendered_version,
                topic_version: part.basis.topic_version,
                official_version: part.basis.official_version,
                wording_version: part.basis.wording_version,
                official_topic_version: part.basis.official_topic_version,
            },
            lineage: part
                .lineage
                .iter()
                .filter(|entry| entry.source != LineageSource::ImpactBasis)
                .map(|entry| lineage_wire(snapshot, entry))
                .collect(),
        })
        .collect()
}

/// Whether every material a stored lineage names as evidence is still
/// common-visible: neither withdrawn, access-lost nor no longer shared with
/// every topic member, and nothing it names derives from a connector
/// material.
pub(super) fn evidence_readable(collected: Option<&Collected>, lineage: &[LineageEntry]) -> bool {
    collected.is_none_or(|collected| !collected.derives_from_connector(lineage))
        && lineage
            .iter()
            .filter(|entry| entry.source == LineageSource::Evidence)
            .all(|entry| {
                collected.is_some_and(|collected| {
                    entry
                        .source_id
                        .is_some_and(|material| collected.visible_materials.contains(&material))
                })
            })
}

/// Whether the stored lineage of a part still equals the recomputed one of
/// its section. A part rendered before the impact lineage (`marked` is false:
/// no `ImpactBasis` marker in its generation) is compared without the
/// invariant and citation entries the recomputation now adds: it neither
/// gains nor loses a standing for what it never recorded.
pub(super) fn lineage_matches(
    stored: &[LineageEntry],
    recomputed: &[LineageEntry],
    marked: bool,
) -> bool {
    if marked {
        return stored == recomputed;
    }
    let evidence_omission = |entry: &LineageEntry| {
        matches!(
            entry.state,
            Some(LineageState::Omitted {
                kind: OmissionKind::Evidence,
                ..
            })
        )
    };
    // The evidence budget now also pays for the marker and the new entries, so
    // a draft that stored an evidence cut keeps a prefix of its evidence when
    // recomputed: the cut itself is not a change, any other difference is.
    let is_evidence = |entry: &&LineageEntry| entry.source == LineageSource::Evidence;
    let stored_evidence: Vec<_> = stored.iter().filter(is_evidence).collect();
    let recomputed_evidence: Vec<_> = recomputed.iter().filter(is_evidence).collect();
    let cut = stored.iter().any(evidence_omission);
    let evidence_ok = if cut {
        recomputed_evidence.len() <= stored_evidence.len()
            && recomputed_evidence == stored_evidence[..recomputed_evidence.len()]
    } else {
        recomputed_evidence == stored_evidence
    };
    let new_only = |entry: &LineageEntry| {
        matches!(
            entry.source,
            LineageSource::Invariant | LineageSource::ClientCitation | LineageSource::ImpactBasis
        ) || matches!(
            entry.state,
            Some(LineageState::Omitted {
                kind: OmissionKind::Invariants | OmissionKind::Citations,
                ..
            })
        )
    };
    let rest = |entry: &&LineageEntry| {
        entry.source != LineageSource::Evidence && !evidence_omission(entry)
    };
    evidence_ok
        && recomputed
            .iter()
            .filter(|entry| !new_only(entry))
            .filter(rest)
            .eq(stored.iter().filter(rest))
}

/// The stored text of a draft whose inputs are all still readable: `None`
/// when a material it used as evidence is no longer common-visible or the
/// stored body is missing.
pub(super) async fn readable_body(
    content: &dyn ContentStorePort,
    record: &DraftRecord,
    collected: Option<&Collected>,
) -> Option<String> {
    let generated = &record.generated;
    if !evidence_readable(collected, &generated.lineage) {
        return None;
    }
    content.get(&generated.body).await.ok().flatten()
}

fn pending_wire(judgement: &Judgement) -> ArtifactPendingWire {
    ArtifactPendingWire {
        parts: judgement
            .affected
            .iter()
            .map(|(section, causes)| ArtifactPendingPartWire {
                heading: section_heading(*section).into(),
                causes: causes
                    .iter()
                    .map(|cause| cause_sentence(cause.kind))
                    .collect(),
            })
            .collect(),
        undetermined: judgement.undetermined,
    }
}

/// The comparison of an updated draft with its base: the exact text of each
/// part rendered again before and after, and why. Hidden entirely when the
/// base text is unreadable or either body lacks the template's boundaries.
fn update_wire(
    record: &DraftRecord,
    base_version: u64,
    causes: &[crate::PartCause],
    base: Option<&str>,
    text: &str,
) -> ArtifactUpdateWire {
    let kind = record.generated.kind;
    let split =
        base.and_then(|base| Some((split_draft(kind, base).ok()?, split_draft(kind, text).ok()?)));
    let Some((before, after)) = split else {
        return ArtifactUpdateWire {
            base_version,
            diff_hidden: true,
            parts: Vec::new(),
        };
    };
    let hidden = || ArtifactUpdateWire {
        base_version,
        diff_hidden: true,
        parts: Vec::new(),
    };
    let mut parts = Vec::with_capacity(record.parts.len());
    for (index, part) in record.parts.iter().enumerate() {
        let (Some(before), Some(after)) = (
            before.sections.get(index).copied(),
            after.sections.get(index).copied(),
        ) else {
            return hidden();
        };
        let regenerated = part.basis.rendered_version == record.generated.version;
        parts.push(ArtifactPartDiffWire {
            heading: section_heading(part.section).into(),
            regenerated,
            changed: regenerated && before != after,
            causes: causes
                .iter()
                .filter(|cause| cause.section == part.section)
                .map(|cause| cause_sentence(cause.kind))
                .collect(),
            before: regenerated.then(|| before.to_owned()),
            after: regenerated.then(|| after.to_owned()),
        });
    }
    ArtifactUpdateWire {
        base_version,
        diff_hidden: false,
        parts,
    }
}

/// The S-10 read: the topic's drafts of every kind newest first with their
/// standing, body and per-section lineage, and the current official content,
/// the same for every current member (a related member reads exactly what an
/// unrelated one does). A draft is identified by its kind and its number: the
/// numbers count per kind, so every map below is keyed by both.
pub struct ArtifactService {
    reads: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
    content: Arc<dyn ContentStorePort>,
    clock: Arc<dyn ClockPort>,
}

impl ArtifactService {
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

    async fn official_body(&self, reference: &ContentRef) -> Result<String, WorkbenchError> {
        self.content
            .get(reference)
            .await?
            .ok_or(WorkbenchError::Unavailable)
    }

    /// Where one stored draft stands now, and its text when it may be shown.
    /// A removed or unreadable input and a missing stored body make it
    /// unavailable and nothing of it is returned; a draft whose official
    /// record is no longer the current one, or whose recomputed lineage
    /// differs from the stored one, needs review.
    async fn standing(
        &self,
        state: &GeneratedArtifactState,
        record: &DraftRecord,
        current_event: Option<Uuid>,
        collected: Option<&Collected>,
        recomputed: &[LineageEntry],
    ) -> (DraftStandingWire, Option<String>) {
        let Some(body) = readable_body(self.content.as_ref(), record, collected).await else {
            return (DraftStandingWire::SourceUnavailable, None);
        };
        // Each part is compared with its own recorded input: a part copied
        // from an earlier draft keeps that draft's basis, so an update never
        // makes an untouched part look stale, nor a stale one look current.
        let unchanged = parts_current(state, record, current_event, recomputed);
        let standing = if unchanged {
            DraftStandingWire::Current
        } else {
            DraftStandingWire::ReviewNeeded
        };
        (standing, Some(body))
    }

    /// The recorded changes that reach each readable draft: derived from the
    /// snapshot already taken, never for a draft whose source is unavailable.
    async fn impacts(
        &self,
        viewer: Uuid,
        snapshot: &WorkbenchSnapshot,
        generated: &GeneratedArtifactState,
        standings: &BTreeMap<DraftKey, (DraftStandingWire, Option<String>)>,
    ) -> Result<
        (
            BTreeMap<DraftKey, Vec<ArtifactImpactWire>>,
            Vec<DraftImpact>,
        ),
        WorkbenchError,
    > {
        let shown = |key: DraftKey| {
            standings
                .get(&key)
                .is_some_and(|(standing, _)| *standing != DraftStandingWire::SourceUnavailable)
        };
        if !generated
            .drafts
            .iter()
            .any(|record| shown((record.generated.kind, record.generated.version)))
        {
            return Ok((BTreeMap::new(), Vec::new()));
        }
        let (_, reconsiderations) = fold_reconsiderations(snapshot)?;
        let premises = premise::recorded_changes(snapshot);
        let causes = context_reason::causes_since(viewer, snapshot, &premises, 0, None);
        let concept = ConceptImpact::of(snapshot)?;
        let found: Vec<_> = derive(snapshot, generated, &reconsiderations, &causes, &concept)
            .into_iter()
            .filter(|impact| shown(impact.key()))
            .collect();
        let mut by_draft: BTreeMap<DraftKey, Vec<ArtifactImpactWire>> = BTreeMap::new();
        for (_, key, wire) in wire_rows(
            viewer,
            snapshot,
            self.content.as_ref(),
            generated,
            &causes,
            &found,
        )
        .await?
        {
            by_draft.entry(key).or_default().push(wire);
        }
        Ok((by_draft, found))
    }

    /// The S-10 read for `viewer`. Non-members, missing topics and a viewer
    /// removed during the read are all `NotFound`; a topic that advanced
    /// during the read is a `Conflict`. One full snapshot and one light
    /// access recheck.
    pub async fn read_reflected(
        &self,
        viewer: Uuid,
        topic_id: Uuid,
    ) -> Result<(ArtifactsWire, LedgerPosition), WorkbenchError> {
        let snapshot = self
            .reads
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(WorkbenchError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(viewer, &snapshot.access).allowed {
            return Err(WorkbenchError::NotFound);
        }
        let generated = fold_generated(&snapshot)?;
        let current = current_official(&snapshot)?;
        let collected = current
            .as_ref()
            .map(|current| collect(&snapshot, viewer, current))
            .transpose()?;
        let recomputed = collected
            .as_ref()
            .map(Collected::lineage)
            .unwrap_or_default();
        let current_event = current.as_ref().map(|current| current.event_id);
        let official = match &current {
            Some(current) => {
                let record = &current.record;
                Some(ArtifactOfficialWire {
                    official_version: record.official_version,
                    wording_version: record.wording_version,
                    topic_version: record.topic_version,
                    wording: self.official_body(&record.wording).await?,
                    conditions: match &record.conditions {
                        Some(reference) => Some(self.official_body(reference).await?),
                        None => None,
                    },
                    uncertainty: match &record.uncertainty {
                        Some(reference) => Some(self.official_body(reference).await?),
                        None => None,
                    },
                })
            }
            None => None,
        };
        let mut standings: BTreeMap<DraftKey, _> = BTreeMap::new();
        for record in generated.drafts.iter().rev() {
            standings.insert(
                (record.generated.kind, record.generated.version),
                self.standing(
                    &generated,
                    record,
                    current_event,
                    collected.as_ref(),
                    &recomputed,
                )
                .await,
            );
        }
        // A failure to judge the impacts never fails the listing, and never
        // reads as "no impacts": each shown draft says they are unavailable.
        let assessed = self
            .impacts(viewer, &snapshot, &generated, &standings)
            .await
            .ok();
        let impacts_failed = assessed.is_none();
        let (mut impacts, raw_impacts) = assessed.unwrap_or_default();
        // The newest draft of each kind is the one an update or a mark of that
        // kind would act on: what the current input still asks of it, part by
        // part. A newer draft of another kind supersedes nothing.
        let newest: BTreeMap<GeneratedArtifactKind, &DraftRecord> = crate::GENERATED_ARTIFACT_KINDS
            .into_iter()
            .filter_map(|kind| generated.latest(kind).map(|record| (kind, record)))
            .collect();
        let mut pending: BTreeMap<GeneratedArtifactKind, ArtifactPendingWire> = BTreeMap::new();
        if let Some(current_event) = current_event {
            for (kind, record) in &newest {
                let shown = standings
                    .get(&(*kind, record.generated.version))
                    .is_some_and(|(standing, _)| *standing != DraftStandingWire::SourceUnavailable);
                if !shown {
                    continue;
                }
                let mut judgement =
                    judge(&generated, record, current_event, &recomputed, &raw_impacts);
                // Without the impact assessment the scope cannot be ruled
                // out: the parts the recorded inputs name stay listed, and
                // the scope is undetermined.
                judgement.undetermined |= impacts_failed;
                if !judgement.is_current() {
                    pending.insert(*kind, pending_wire(&judgement));
                }
            }
        }
        // The standing bodies, kept for the comparison of updated drafts.
        let bodies: BTreeMap<DraftKey, Option<String>> = standings
            .iter()
            .map(|(key, (_, body))| (*key, body.clone()))
            .collect();
        let mut drafts = Vec::with_capacity(generated.drafts.len());
        for record in generated.drafts.iter().rev() {
            let draft = &record.generated;
            let key: DraftKey = (draft.kind, draft.version);
            let Some((standing, body)) = standings.remove(&key) else {
                continue;
            };
            let shown = standing != DraftStandingWire::SourceUnavailable;
            let sections = if shown {
                sections_wire(&snapshot, record)
            } else {
                Vec::new()
            };
            let update = match (&record.origin, body.as_deref()) {
                (
                    DraftOrigin::Regenerated {
                        base_version,
                        causes,
                    },
                    Some(text),
                ) if shown => {
                    let base = bodies
                        .get(&(draft.kind, *base_version))
                        .and_then(|base| base.as_deref());
                    Some(update_wire(record, *base_version, causes, base, text))
                }
                _ => None,
            };
            let mark = generated.mark_of(draft.kind, draft.version);
            let is_newest = newest
                .get(&draft.kind)
                .is_some_and(|newest| newest.generated.version == draft.version);
            drafts.push(ArtifactDraftWire {
                kind: label(draft.kind).into(),
                version: draft.version,
                generated_topic_version: draft.generated_topic_version,
                official_version: draft.official_version,
                wording_version: draft.wording_version,
                official_topic_version: draft.official_topic_version,
                generated_by: member_name(&snapshot, draft.generated_by),
                standing,
                status: if mark.is_some() {
                    ArtifactStatusWire::OfficialMarked
                } else {
                    ArtifactStatusWire::Draft
                },
                superseded: !is_newest,
                mark: mark.filter(|_| shown).map(|mark| ArtifactMarkWire {
                    marked_by: member_name(&snapshot, mark.marked_by),
                    marked_topic_version: mark.marked_topic_version,
                }),
                update,
                pending: if is_newest {
                    pending.get(&draft.kind).cloned()
                } else {
                    None
                },
                body,
                sections,
                impacts: impacts.remove(&key).unwrap_or_default(),
                impacts_unavailable: impacts_failed && shown,
            });
        }
        recheck_topic_access(
            &self.access,
            viewer,
            snapshot.access.facts.topic_id,
            snapshot.access.facts.version,
        )
        .await?;
        Ok((
            ArtifactsWire {
                schema_version: 1,
                topic_version: snapshot.access.facts.version,
                read_at_micros: self.clock.now_micros(),
                official_stream_version: current
                    .as_ref()
                    .map_or(0, |current| current.official_stream_version),
                generated_version: generated.version,
                official,
                drafts,
            },
            snapshot.access.authorization_position,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A whole generation's lineage: marked when it holds the marker.
    fn whole_matches(stored: &[LineageEntry], recomputed: &[LineageEntry]) -> bool {
        let marked = stored
            .iter()
            .any(|entry| entry.source == LineageSource::ImpactBasis);
        lineage_matches(stored, recomputed, marked)
    }

    fn entry(section: DraftSection, source: LineageSource, version: Option<u64>) -> LineageEntry {
        LineageEntry {
            section,
            source,
            event_id: Uuid::from_u128(1),
            content: None,
            source_id: None,
            related_id: None,
            version,
            state: None,
            member: None,
            statement: None,
        }
    }

    fn earlier() -> Vec<LineageEntry> {
        vec![
            entry(
                DraftSection::OfficialDecision,
                LineageSource::OfficialWording,
                Some(1),
            ),
            entry(
                DraftSection::PremisesAndEvidence,
                LineageSource::PremiseClaim,
                Some(2),
            ),
        ]
    }

    fn with_impact_lineage(mut base: Vec<LineageEntry>) -> Vec<LineageEntry> {
        let at = 1;
        base.splice(
            at..at,
            [
                entry(
                    DraftSection::PremisesAndEvidence,
                    LineageSource::ImpactBasis,
                    Some(1),
                ),
                entry(
                    DraftSection::PremisesAndEvidence,
                    LineageSource::Invariant,
                    Some(1),
                ),
                LineageEntry {
                    state: Some(LineageState::Omitted {
                        kind: OmissionKind::Citations,
                        count: 2,
                    }),
                    ..entry(
                        DraftSection::PremisesAndEvidence,
                        LineageSource::Omission,
                        None,
                    )
                },
                entry(
                    DraftSection::PremisesAndEvidence,
                    LineageSource::ClientCitation,
                    Some(1),
                ),
            ],
        );
        base
    }

    #[test]
    fn a_draft_from_before_the_impact_lineage_is_compared_without_the_new_entries() {
        let stored = earlier();
        assert!(whole_matches(&stored, &with_impact_lineage(earlier())));
        let mut changed = with_impact_lineage(earlier());
        changed[5].version = Some(3);
        assert!(!whole_matches(&stored, &changed));
    }

    #[test]
    fn a_draft_with_the_impact_lineage_is_compared_in_full() {
        let stored = with_impact_lineage(earlier());
        assert!(whole_matches(&stored, &stored));
        assert!(
            !whole_matches(&stored, &earlier()),
            "an invariant the draft listed that is gone changes it"
        );
        let mut revised = stored.clone();
        revised[2].version = Some(2);
        assert!(!whole_matches(&stored, &revised));
        // Even a draft that listed none records the marker, so an invariant
        // proposed later is a change.
        let empty = {
            let mut base = earlier();
            base.insert(
                1,
                entry(
                    DraftSection::PremisesAndEvidence,
                    LineageSource::ImpactBasis,
                    Some(1),
                ),
            );
            base
        };
        assert!(whole_matches(&empty, &empty));
        assert!(!whole_matches(&empty, &with_impact_lineage(earlier())));
    }

    #[test]
    fn an_old_draft_near_the_evidence_cap_is_not_flipped_by_the_new_budget() {
        let evidence = |n: u128| LineageEntry {
            source_id: Some(Uuid::from_u128(n)),
            ..entry(
                DraftSection::PremisesAndEvidence,
                LineageSource::Evidence,
                Some(1),
            )
        };
        let omission = |count| LineageEntry {
            state: Some(LineageState::Omitted {
                kind: OmissionKind::Evidence,
                count,
            }),
            ..entry(
                DraftSection::PremisesAndEvidence,
                LineageSource::Omission,
                None,
            )
        };
        let stored = vec![evidence(1), evidence(2), evidence(3), omission(2)];
        // The budget shrank by the new entries: one fewer kept, one more cut.
        let recomputed = vec![evidence(1), evidence(2), omission(3)];
        assert!(whole_matches(&stored, &recomputed));
        // An evidence entry that changed is still a change.
        let mut changed = recomputed.clone();
        changed[0].version = Some(2);
        assert!(!whole_matches(&stored, &changed));
        // Without a stored cut the evidence is compared exactly.
        assert!(!whole_matches(&stored[..3], &recomputed[..2]));
        // A marked draft is always compared in full.
        let mut marked = stored.clone();
        marked.insert(
            0,
            entry(
                DraftSection::PremisesAndEvidence,
                LineageSource::ImpactBasis,
                Some(1),
            ),
        );
        assert!(!whole_matches(&marked, &recomputed));
    }
}
