// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::super::official::current_official;
use super::super::workbench::{objection_status_label, state_label, WorkbenchError};
use super::super::{member_name, recheck_topic_access};
use super::context::{collect, Collected};
use super::fold_generated;
use crate::{
    AccessReadPort, AccessService, ClockPort, ContentRef, ContentStorePort, DraftRecord,
    DraftSection, GeneratedArtifactKind, LedgerPosition, LineageEntry, LineageSource, LineageState,
    OmissionKind, Uuid, WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_wire::artifact::{
    ArtifactDraftWire, ArtifactLineageWire, ArtifactOfficialWire, ArtifactSectionWire,
    ArtifactsWire, DraftStandingWire,
};
use std::sync::Arc;

/// The template sections in order with their headings.
const SECTIONS: [(DraftSection, &str); 5] = [
    (DraftSection::OfficialDecision, "Official decision"),
    (
        DraftSection::ConditionsAndUncertainty,
        "Conditions and uncertainty",
    ),
    (DraftSection::PremisesAndEvidence, "Premises and evidence"),
    (
        DraftSection::OpenDissent,
        "Open dissent and unresolved points",
    ),
    (DraftSection::Unconfirmed, "Unconfirmed"),
];

fn source_label(source: LineageSource) -> &'static str {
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
    }
}

fn state_text(state: LineageState) -> String {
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

fn sections_wire(
    snapshot: &WorkbenchSnapshot,
    lineage: &[LineageEntry],
) -> Vec<ArtifactSectionWire> {
    SECTIONS
        .iter()
        .map(|(section, heading)| ArtifactSectionWire {
            heading: (*heading).into(),
            lineage: lineage
                .iter()
                .filter(|entry| entry.section == *section)
                .map(|entry| lineage_wire(snapshot, entry))
                .collect(),
        })
        .collect()
}

/// Whether every material a stored lineage names as evidence is still
/// common-visible: neither withdrawn, access-lost nor no longer shared with
/// every topic member.
fn evidence_readable(collected: Option<&Collected>, lineage: &[LineageEntry]) -> bool {
    lineage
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

/// The S-10 read: the topic's PRD drafts newest first with their standing,
/// body and per-section lineage, and the current official content, the same
/// for every current member (a related member reads exactly what an
/// unrelated one does).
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
        record: &DraftRecord,
        current_event: Option<Uuid>,
        collected: Option<&Collected>,
        recomputed: &[LineageEntry],
    ) -> (DraftStandingWire, Option<String>) {
        let generated = &record.generated;
        if !evidence_readable(collected, &generated.lineage) {
            return (DraftStandingWire::SourceUnavailable, None);
        }
        let Ok(Some(body)) = self.content.get(&generated.body).await else {
            return (DraftStandingWire::SourceUnavailable, None);
        };
        let unchanged =
            current_event == Some(generated.official_event_id) && recomputed == generated.lineage;
        let standing = if unchanged {
            DraftStandingWire::Current
        } else {
            DraftStandingWire::ReviewNeeded
        };
        (standing, Some(body))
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
        let mut drafts = Vec::with_capacity(generated.drafts.len());
        for record in generated.drafts.iter().rev() {
            let draft = &record.generated;
            let (standing, body) = self
                .standing(record, current_event, collected.as_ref(), &recomputed)
                .await;
            let sections = if standing == DraftStandingWire::SourceUnavailable {
                Vec::new()
            } else {
                sections_wire(&snapshot, &draft.lineage)
            };
            drafts.push(ArtifactDraftWire {
                kind: match draft.kind {
                    GeneratedArtifactKind::Prd => "PRD".into(),
                },
                version: draft.version,
                generated_topic_version: draft.generated_topic_version,
                official_version: draft.official_version,
                wording_version: draft.wording_version,
                official_topic_version: draft.official_topic_version,
                generated_by: member_name(&snapshot, draft.generated_by),
                standing,
                body,
                sections,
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
