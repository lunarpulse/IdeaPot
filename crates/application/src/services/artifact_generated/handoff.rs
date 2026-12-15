// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! What an external handoff reads of the generated-artifact and official
//! content: the same `collect` (common-visible inputs of the current official
//! record) and the same draft standing the S-10 read judges, taken from the
//! snapshot the caller already holds. Nothing here reads a second snapshot or
//! any private input: `collect` leaves Registrant, Only-me, private-session
//! and partially shared inputs without a trace.
use super::super::official::CurrentOfficial;
use super::context::{collect, Collected, PointKind, PremiseItem};
use super::fold_generated;
use super::impact::DraftImpact;
use super::judge::{judge, parts_current};
use super::kind::label;
use super::read::{evidence_readable, section_heading, source_label, state_text};
use crate::services::body_if_present;
use crate::services::workbench::WorkbenchError;
use crate::{
    ContentStorePort, DraftRecord, EpistemicState, GeneratedArtifactKind, GeneratedArtifactState,
    LineageSource, ObjectionStatus, Uuid, WorkbenchSnapshot,
};
use ideapot_domain::agreement::official_stream_id;
use ideapot_domain::artifact::generated::generated_artifact_stream_id;
use ideapot_domain::delivery::ExportInput;
use ideapot_wire::{
    BundleAgreementV1, BundleArtifactKindV1, BundleArtifactV1, BundleClaimStateV1,
    BundleClientReviewV1, BundleEvidenceV1, BundleInvariantV1, BundleLineageV1, BundleMarkingV1,
    BundleOfficialV1, BundleOmissionKindV1, BundleOmissionV1, BundlePointKindV1,
    BundlePointStateV1, BundlePointV1, BundlePremiseV1,
};
use std::collections::BTreeMap;

/// Where one stored draft stands for a handoff.
pub(crate) enum DraftStanding {
    /// Every part equals the recomputed input; carries the stored body.
    Current(String),
    /// A part's recorded input differs from the current one.
    ReviewNeeded,
    /// A source is no longer common-visible or the body is missing.
    Unavailable,
}

/// The generated drafts and the common-visible official inputs of one
/// snapshot, judged once for a handoff.
pub(crate) struct GeneratedInputs {
    generated: GeneratedArtifactState,
    current: Option<CurrentOfficial>,
    collected: Option<Collected>,
}

fn claim_state(state: EpistemicState) -> BundleClaimStateV1 {
    match state {
        EpistemicState::VerifiedFact => BundleClaimStateV1::VerifiedFact,
        EpistemicState::ConditionalAssumption => BundleClaimStateV1::ConditionalAssumption,
        EpistemicState::IfPremise => BundleClaimStateV1::IfPremise,
        EpistemicState::Uncertainty => BundleClaimStateV1::Uncertainty,
    }
}

/// `collect` only lists conditional, if and uncertain claims as points; a
/// verified fact there is a broken invariant and fails the request rather
/// than being written into an external bundle as something else.
fn point_state(state: EpistemicState) -> Result<BundlePointStateV1, WorkbenchError> {
    match state {
        EpistemicState::ConditionalAssumption => Ok(BundlePointStateV1::ConditionalAssumption),
        EpistemicState::IfPremise => Ok(BundlePointStateV1::IfPremise),
        EpistemicState::Uncertainty => Ok(BundlePointStateV1::Uncertainty),
        EpistemicState::VerifiedFact => Err(WorkbenchError::Unavailable),
    }
}

fn artifact_kind(kind: GeneratedArtifactKind) -> BundleArtifactKindV1 {
    match kind {
        GeneratedArtifactKind::Prd => BundleArtifactKindV1::Prd,
        GeneratedArtifactKind::Ux => BundleArtifactKindV1::Ux,
        GeneratedArtifactKind::Architecture => BundleArtifactKindV1::Architecture,
        GeneratedArtifactKind::Epic => BundleArtifactKindV1::Epic,
        GeneratedArtifactKind::Story => BundleArtifactKindV1::Story,
    }
}

impl GeneratedInputs {
    /// No generated drafts and no official record, for unit tests of the
    /// bundle assembly.
    #[cfg(test)]
    pub(crate) fn empty() -> Self {
        Self {
            generated: GeneratedArtifactState::default(),
            current: None,
            collected: None,
        }
    }

    /// Folds the generated stream and collects the common-visible inputs of
    /// the current official record for `viewer`, a current member (the
    /// collected inputs are the same for every member).
    pub(crate) fn of(snapshot: &WorkbenchSnapshot, viewer: Uuid) -> Result<Self, WorkbenchError> {
        let generated = fold_generated(snapshot)?;
        let current = super::super::official::current_official(snapshot)?;
        let collected = current
            .as_ref()
            .map(|current| collect(snapshot, viewer, current))
            .transpose()?;
        Ok(Self {
            generated,
            current,
            collected,
        })
    }

    pub(crate) fn current(&self) -> Option<&CurrentOfficial> {
        self.current.as_ref()
    }

    pub(crate) fn generated(&self) -> &GeneratedArtifactState {
        &self.generated
    }

    /// Whether the official content (and so every draft built on it) rests on
    /// a claim citing a material that is not written for every member.
    pub(crate) fn private_lineage(&self) -> bool {
        self.collected
            .as_ref()
            .is_some_and(|collected| collected.private_lineage)
    }

    /// Whether a stored draft's recorded lineage reaches a connector material
    /// or a record derived from one, however long ago it was generated.
    pub(crate) fn draft_private(&self, record: &DraftRecord) -> bool {
        self.collected.as_ref().is_some_and(|collected| {
            let lineage = &record.generated.lineage;
            collected.derives_from_connector(lineage) || collected.wording_from_connector(lineage)
        })
    }

    /// The counts a candidate's lineage line shows, from common-visible
    /// inputs only: premise claims, evidence materials, open points.
    pub(crate) fn official_counts(&self) -> Option<(usize, usize, usize)> {
        self.collected.as_ref().map(|collected| {
            (
                collected.premises.len(),
                collected
                    .premises
                    .iter()
                    .map(|premise| premise.evidence.len())
                    .sum(),
                collected.points.len(),
            )
        })
    }

    /// How many inputs a draft recorded (its lineage without the impact
    /// marker).
    pub(crate) fn recorded_inputs(record: &DraftRecord) -> usize {
        record
            .generated
            .lineage
            .iter()
            .filter(|entry| entry.source != LineageSource::ImpactBasis)
            .count()
    }

    /// The draft's standing on this snapshot, the same judgement as the
    /// S-10 read: unreadable sources make it unavailable, a part that no
    /// longer equals its recomputed input makes it need review.
    pub(crate) async fn standing(
        &self,
        content: &dyn ContentStorePort,
        record: &DraftRecord,
    ) -> Result<DraftStanding, WorkbenchError> {
        // A source that is no longer common-visible or a missing body makes
        // the draft unavailable; a content port failure fails the request
        // (it is never read as "unavailable" or "none").
        if !evidence_readable(self.collected.as_ref(), &record.generated.lineage) {
            return Ok(DraftStanding::Unavailable);
        }
        let Some(body) = content.get(&record.generated.body).await? else {
            return Ok(DraftStanding::Unavailable);
        };
        let recomputed = self
            .collected
            .as_ref()
            .map(Collected::lineage)
            .unwrap_or_default();
        Ok(
            if parts_current(
                &self.generated,
                record,
                self.current.as_ref().map(|current| current.event_id),
                &recomputed,
            ) {
                DraftStanding::Current(body)
            } else {
                DraftStanding::ReviewNeeded
            },
        )
    }

    /// Whether S-10 asks something of this draft: the one `judge` the read
    /// uses for the `pending` parts of a newest draft (a part whose recorded
    /// input differs, a recorded change that names a part, an undetermined
    /// scope), or no official content to compare with. `impacts` are the ones
    /// the caller derived; only those of this draft count.
    pub(crate) fn needs_review(&self, record: &DraftRecord, impacts: &[DraftImpact]) -> bool {
        let Some(current) = &self.current else {
            return true;
        };
        let recomputed = self
            .collected
            .as_ref()
            .map(Collected::lineage)
            .unwrap_or_default();
        !judge(
            &self.generated,
            record,
            current.event_id,
            &recomputed,
            impacts,
        )
        .is_current()
    }

    /// The draft as the bundle carries it: its stored text and its recorded
    /// lineage by section and source, with neither the marker nor a person.
    pub(crate) fn draft_bundle(&self, record: &DraftRecord, body: String) -> BundleArtifactV1 {
        let draft = &record.generated;
        BundleArtifactV1 {
            kind: artifact_kind(draft.kind),
            version: draft.version,
            marking: if self.generated.mark_of(draft.kind, draft.version).is_some() {
                BundleMarkingV1::OfficialMarked
            } else {
                BundleMarkingV1::Draft
            },
            based_on_official_version: draft.official_version,
            generated_topic_version: draft.generated_topic_version,
            body,
            lineage: draft
                .lineage
                .iter()
                .filter(|entry| entry.source != LineageSource::ImpactBasis)
                .map(|entry| BundleLineageV1 {
                    section: section_heading(entry.section).into(),
                    source: source_label(entry.source).into(),
                    state: entry.state.map(state_text),
                    version: entry.version,
                })
                .collect(),
        }
    }

    /// The text of a draft kind in a candidate or exclusion title.
    pub(crate) fn kind_label(kind: GeneratedArtifactKind) -> &'static str {
        label(kind)
    }

    /// The wire kind of a draft kind.
    pub(crate) fn kind_wire(kind: GeneratedArtifactKind) -> BundleArtifactKindV1 {
        artifact_kind(kind)
    }

    /// The official content as the bundle carries it, from the common-visible
    /// inputs; `None` when a text it needs is missing (the item is then
    /// unavailable). The agreement and the client review are judged by the
    /// caller from the same snapshot.
    pub(crate) async fn official_bundle(
        &self,
        content: &dyn ContentStorePort,
        agreement: BundleAgreementV1,
        client_review: BundleClientReviewV1,
    ) -> Result<Option<BundleOfficialV1>, WorkbenchError> {
        let Some(collected) = &self.collected else {
            return Ok(None);
        };
        let official = &collected.official;
        let Some(wording) = body_if_present(content, &official.wording).await? else {
            return Ok(None);
        };
        let mut optional = Vec::with_capacity(2);
        for reference in [&official.conditions, &official.uncertainty] {
            optional.push(match reference {
                Some(reference) => match body_if_present(content, reference).await? {
                    Some(body) => Some(body),
                    None => return Ok(None),
                },
                None => None,
            });
        }
        let uncertainty = optional.pop().flatten();
        let conditions = optional.pop().flatten();

        let mut invariants = Vec::with_capacity(collected.invariants.len());
        for invariant in &collected.invariants {
            let Some(statement) = body_if_present(content, &invariant.statement).await? else {
                return Ok(None);
            };
            invariants.push(BundleInvariantV1 {
                number: invariant.number,
                version: invariant.version,
                statement,
            });
        }
        let mut premises = Vec::with_capacity(collected.premises.len());
        for (index, premise) in collected.premises.iter().enumerate() {
            let Some(premise) = premise_bundle(content, index, premise).await? else {
                return Ok(None);
            };
            premises.push(premise);
        }
        let mut open_points = Vec::with_capacity(collected.points.len());
        for point in &collected.points {
            let Some(body) = body_if_present(content, &point.body).await? else {
                return Ok(None);
            };
            open_points.push(match &point.kind {
                PointKind::Objection { status, .. } => BundlePointV1 {
                    kind: BundlePointKindV1::Objection,
                    text: body,
                    state: if *status == ObjectionStatus::Reviewing {
                        BundlePointStateV1::UnderReview
                    } else {
                        BundlePointStateV1::Unresolved
                    },
                    disputes: None,
                },
                PointKind::Conditional { state } => BundlePointV1 {
                    kind: BundlePointKindV1::ConditionalClaim,
                    text: body,
                    state: point_state(*state)?,
                    disputes: None,
                },
                PointKind::Dispute { related_body, .. } => {
                    let Some(related) = body_if_present(content, related_body).await? else {
                        return Ok(None);
                    };
                    BundlePointV1 {
                        kind: BundlePointKindV1::Dispute,
                        text: body,
                        state: BundlePointStateV1::Unresolved,
                        disputes: Some(related),
                    }
                }
            });
        }
        Ok(Some(BundleOfficialV1 {
            official_version: official.official_version,
            wording_version: official.wording_version,
            agreed_topic_version: official.topic_version,
            wording,
            conditions,
            uncertainty,
            agreement,
            client_review,
            invariants,
            premises,
            open_points,
        }))
    }

    /// The recorded inputs of the official content a bundle carries: every
    /// lineage entry of the recomputed collection (the event it comes from
    /// and its text), without the impact marker, and the disputed claim's
    /// text a dispute carries next to its own (the lineage entry names only
    /// the disputing claim's text).
    pub(crate) fn official_inputs(&self) -> Vec<ExportInput> {
        let Some(collected) = &self.collected else {
            return Vec::new();
        };
        let mut inputs: Vec<ExportInput> = collected
            .lineage()
            .into_iter()
            .filter(|entry| entry.source != LineageSource::ImpactBasis)
            .map(|entry| ExportInput {
                event_id: entry.event_id,
                content: entry.content,
            })
            .collect();
        for point in &collected.points {
            if let PointKind::Dispute { related_body, .. } = &point.kind {
                inputs.push(ExportInput {
                    event_id: point.event_id,
                    content: Some(related_body.clone()),
                });
            }
        }
        inputs
    }

    /// The recorded inputs of a draft a bundle carries: its recorded lineage
    /// (without the impact marker), the draft itself with its body and the
    /// official record it is based on.
    pub(crate) fn draft_inputs(record: &DraftRecord) -> Vec<ExportInput> {
        let draft = &record.generated;
        let mut inputs = vec![
            ExportInput {
                event_id: record.event_id,
                content: Some(draft.body.clone()),
            },
            ExportInput {
                event_id: draft.official_event_id,
                content: None,
            },
        ];
        inputs.extend(
            draft
                .lineage
                .iter()
                .filter(|entry| entry.source != LineageSource::ImpactBasis)
                .map(|entry| ExportInput {
                    event_id: entry.event_id,
                    content: entry.content.clone(),
                }),
        );
        inputs
    }

    /// The streams this judgement read, with their versions on the snapshot:
    /// the generated and official streams and every source stream the
    /// collection used.
    pub(crate) fn streams(&self, topic_id: Uuid) -> BTreeMap<Uuid, u64> {
        let mut streams = BTreeMap::new();
        streams.insert(
            generated_artifact_stream_id(topic_id),
            self.generated.version,
        );
        if let Some(current) = &self.current {
            streams.insert(
                official_stream_id(topic_id),
                current.official_stream_version,
            );
        }
        if let Some(collected) = &self.collected {
            for (stream, version) in &collected.streams {
                streams.entry(*stream).or_insert(*version);
            }
        }
        streams
    }

    /// What the existing limits left out of the official content: the kind and
    /// the count of what every member can see, in lineage order.
    pub(crate) fn omissions(&self) -> Vec<BundleOmissionV1> {
        let Some(collected) = &self.collected else {
            return Vec::new();
        };
        [
            (
                BundleOmissionKindV1::Invariants,
                collected.invariants_omitted,
                collected.invariants_omitted > 0,
            ),
            (
                BundleOmissionKindV1::PremiseChain,
                0,
                collected.chain_truncated,
            ),
            (
                BundleOmissionKindV1::Evidence,
                collected.evidence_omitted,
                collected.evidence_omitted > 0,
            ),
            (
                BundleOmissionKindV1::Citations,
                collected.citations_omitted,
                collected.citations_omitted > 0,
            ),
            (
                BundleOmissionKindV1::OpenPoints,
                collected.points_omitted,
                collected.points_omitted > 0,
            ),
        ]
        .into_iter()
        .filter_map(|(kind, count, shown)| shown.then_some(BundleOmissionV1 { kind, count }))
        .collect()
    }
}

async fn premise_bundle(
    content: &dyn ContentStorePort,
    index: usize,
    premise: &PremiseItem,
) -> Result<Option<BundlePremiseV1>, WorkbenchError> {
    let Some(body) = body_if_present(content, &premise.body).await? else {
        return Ok(None);
    };
    let condition = match &premise.condition {
        Some(reference) => match body_if_present(content, reference).await? {
            Some(condition) => Some(condition),
            None => return Ok(None),
        },
        None => None,
    };
    let mut evidence = Vec::with_capacity(premise.evidence.len());
    for item in &premise.evidence {
        let Some(title) = body_if_present(content, &item.title).await? else {
            return Ok(None);
        };
        evidence.push(BundleEvidenceV1 {
            title,
            version: item.version,
        });
    }
    Ok(Some(BundlePremiseV1 {
        number: index as u64 + 1,
        text: body,
        state: claim_state(premise.state),
        depth: premise.depth as u64,
        condition,
        evidence,
    }))
}
