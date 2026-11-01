// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Read-only, viewer-authorized explanations of existing context-change causes.
use std::collections::BTreeMap;

use super::workbench::{state_label, WorkbenchError};
use crate::{
    AccessReadPort, AccessService, ChangeCause, ChangeCauseKind, ChangeTarget, ContentStorePort,
    DomainEvent, Uuid, WorkbenchSnapshot,
};

pub(crate) const GENERIC_REASON: &str = "Topic context changed — review your understanding again.";

pub(crate) struct ContextCause {
    cause: ChangeCause,
    pub(crate) topic_version: u64,
    valid: bool,
}

impl ContextCause {
    /// The event that made the context change; an identity, never shown.
    pub(crate) fn event_id(&self) -> Uuid {
        self.cause.event_id
    }
}

/// Topic context advances cover changes after the first invalidation, whose
/// alignment stream deliberately does not receive repeated invalidations.
pub(crate) fn causes_since(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    since: u64,
    alignment: Option<Uuid>,
) -> Vec<ContextCause> {
    let topic = snapshot.access.facts.topic_id;
    let mut version = 0;
    let mut seen = BTreeMap::new();
    let mut causes = Vec::new();
    for record in &snapshot.events {
        if record.header.stream_id == topic {
            version += 1;
        }
        let cause = match &record.event {
            DomainEvent::TopicContextAdvanced(event)
                if record.header.stream_id == topic
                    && event.topic_id == topic
                    && version > since
                    && version <= snapshot.access.facts.version =>
            {
                event
                    .cause
                    .clone()
                    .map(|cause| (cause, event.material_id, event.material_version, version))
            }
            DomainEvent::TopicInvariantRevised(event)
                if record.header.stream_id == topic
                    && event.topic_id == topic
                    && version > since
                    && version <= snapshot.access.facts.version =>
            {
                Some((
                    ChangeCause {
                        kind: ChangeCauseKind::InvariantRevised,
                        target: ChangeTarget::Invariant {
                            id: event.invariant_id,
                        },
                        event_id: record.header.event_id,
                    },
                    None,
                    None,
                    version,
                ))
            }
            DomainEvent::AlignmentInvalidated(event)
                if alignment == Some(event.alignment_id)
                    && event.topic_id == topic
                    && event.topic_version > since =>
            {
                event.cause.clone().map(|cause| {
                    (
                        cause,
                        event.material_id,
                        event.material_version,
                        event.topic_version,
                    )
                })
            }
            _ => None,
        };
        if let Some((cause, material_id, material_version, topic_version)) = cause {
            let valid = valid_cause(viewer, snapshot, &cause, material_id, material_version);
            if let Some(&index) = seen.get(&cause.event_id) {
                // Every explicit carrier must verify; a valid duplicate cannot
                // turn a malformed topic/alignment reaction into a specific reason.
                let entry: &mut ContextCause = &mut causes[index];
                entry.valid &= valid;
            } else {
                seen.insert(cause.event_id, causes.len());
                causes.push(ContextCause {
                    cause,
                    topic_version,
                    valid,
                });
            }
        }
    }
    causes
}

/// A material cause must match its exact source, target, stream and topic, and
/// the registration must still be visible at this read's authorization snapshot.
pub(crate) fn material_source<'a>(
    viewer: Uuid,
    snapshot: &'a WorkbenchSnapshot,
    cause: &ChangeCause,
) -> Option<(
    &'a ideapot_domain::source::MaterialRegistered,
    &'a crate::RecordedDomainEvent,
)> {
    let ChangeTarget::Material { id } = cause.target else {
        return None;
    };
    let topic = snapshot.access.facts.topic_id;
    let material = snapshot
        .events
        .iter()
        .find_map(|record| match &record.event {
            DomainEvent::MaterialRegistered(event)
                if record.header.stream_id == id
                    && event.material_id == id
                    && event.topic_id == topic =>
            {
                Some(event)
            }
            _ => None,
        })?;
    if !AccessService::<dyn AccessReadPort>::material_visible(viewer, snapshot, material) {
        return None;
    }
    let source = snapshot.events.iter().find(|record| {
        record.header.event_id == cause.event_id
            && record.header.stream_id == id
            && match (&record.event, cause.kind) {
                (DomainEvent::MaterialRevised(event), ChangeCauseKind::MaterialRevised) => {
                    event.material_id == id && event.topic_id == topic
                }
                (DomainEvent::MaterialWithdrawn(event), ChangeCauseKind::MaterialWithdrawn) => {
                    event.material_id == id && event.topic_id == topic
                }
                (DomainEvent::MaterialAccessLost(event), ChangeCauseKind::MaterialAccessLost) => {
                    event.material_id == id && event.topic_id == topic
                }
                _ => false,
            }
    })?;
    Some((material, source))
}

pub(crate) fn valid_cause(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    cause: &ChangeCause,
    material_id: Option<Uuid>,
    material_version: Option<u64>,
) -> bool {
    match cause.kind {
        ChangeCauseKind::MaterialRevised
        | ChangeCauseKind::MaterialWithdrawn
        | ChangeCauseKind::MaterialAccessLost => {
            let Some((material, source)) = material_source(viewer, snapshot, cause) else {
                return false;
            };
            if material_id != Some(material.material_id) {
                return false;
            }
            let mut version = 1;
            for record in &snapshot.events {
                if record.header.stream_id == material.material_id {
                    if let DomainEvent::MaterialRevised(event) = &record.event {
                        if event.material_id == material.material_id
                            && event.topic_id == material.topic_id
                        {
                            version = event.version;
                        }
                    }
                }
                if record.header.event_id == source.header.event_id {
                    break;
                }
            }
            material_version == Some(version)
        }
        ChangeCauseKind::ClaimCorrected => {
            material_id.is_none()
                && material_version.is_none()
                && super::ai_impact::authorized_claim_correction(viewer, snapshot, cause).is_some()
        }
        ChangeCauseKind::InvariantRevised => {
            material_id.is_none()
                && material_version.is_none()
                && super::ai_impact::authorized_invariant_revision(viewer, snapshot, cause)
                    .is_some()
        }
    }
}

fn excerpt(body: &str) -> String {
    let mut chars = body.chars();
    let mut text: String = chars.by_ref().take(160).collect();
    if chars.next().is_some() {
        text.push('…');
    }
    text
}

async fn resolve(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    cause: &ChangeCause,
) -> Result<Option<String>, WorkbenchError> {
    match cause.kind {
        ChangeCauseKind::MaterialRevised
        | ChangeCauseKind::MaterialWithdrawn
        | ChangeCauseKind::MaterialAccessLost => {
            let Some((material, source)) = material_source(viewer, snapshot, cause) else {
                return Ok(None);
            };
            let Some(title) = content.get(&material.title).await? else {
                return Ok(None);
            };
            let (action, reason) = match &source.event {
                DomainEvent::MaterialRevised(event) => (
                    format!(
                        "changed from v{} to v{}",
                        event.version.saturating_sub(1),
                        event.version
                    ),
                    &event.reason,
                ),
                DomainEvent::MaterialWithdrawn(event) => ("was withdrawn".into(), &event.reason),
                DomainEvent::MaterialAccessLost(event) => {
                    ("has an unavailable original location".into(), &event.reason)
                }
                _ => return Ok(None),
            };
            let Some(reason) = content.get(reason).await? else {
                return Ok(None);
            };
            let mut topic_version = 0;
            let mut changed_at = None;
            for record in &snapshot.events {
                if record.header.stream_id == snapshot.access.facts.topic_id {
                    topic_version += 1;
                    if matches!(&record.event, DomainEvent::TopicContextAdvanced(event)
                        if event.topic_id == snapshot.access.facts.topic_id
                            && event.cause.as_ref() == Some(cause))
                    {
                        changed_at = Some(topic_version);
                        break;
                    }
                }
                if let DomainEvent::AlignmentInvalidated(event) = &record.event {
                    if event.topic_id == snapshot.access.facts.topic_id
                        && event.cause.as_ref() == Some(cause)
                    {
                        changed_at = Some(event.topic_version);
                    }
                }
            }
            let Some(topic_version) = changed_at else {
                return Ok(None);
            };
            Ok(Some(format!("No longer current: “{title}” {action} at Topic v{topic_version}. Reason: {reason}.")))
        }
        ChangeCauseKind::ClaimCorrected => {
            let Some((index, record)) =
                super::ai_impact::authorized_claim_correction(viewer, snapshot, cause)
            else {
                return Ok(None);
            };
            let DomainEvent::ClaimReviewed(review) = &record.event else {
                return Ok(None);
            };
            let mut body = None;
            let mut previous = None;
            for record in &snapshot.events[..index] {
                if record.header.stream_id != review.claim_id {
                    continue;
                }
                match &record.event {
                    DomainEvent::ClaimRecorded(event)
                        if event.claim_id == review.claim_id
                            && event.topic_id == review.topic_id =>
                    {
                        body = Some(&event.body);
                        previous = Some(event.state);
                    }
                    DomainEvent::ClaimReviewed(event)
                        if event.claim_id == review.claim_id
                            && event.topic_id == review.topic_id =>
                    {
                        previous = Some(event.state)
                    }
                    _ => {}
                }
            }
            let (Some(body), Some(previous)) = (body, previous) else {
                return Ok(None);
            };
            let Some(body) = content.get(body).await? else {
                return Ok(None);
            };
            Ok(Some(format!(
                "A claim was corrected after an objection: “{}” {} → {}",
                excerpt(&body),
                state_label(previous),
                state_label(review.state)
            )))
        }
        ChangeCauseKind::InvariantRevised => {
            let Some((index, record)) =
                super::ai_impact::authorized_invariant_revision(viewer, snapshot, cause)
            else {
                return Ok(None);
            };
            let DomainEvent::TopicInvariantRevised(revision) = &record.event else {
                return Ok(None);
            };
            let mut version = 0;
            for record in &snapshot.events[..=index] {
                if record.header.stream_id != revision.topic_id {
                    continue;
                }
                match &record.event {
                    DomainEvent::TopicInvariantProposed(event)
                        if event.topic_id == revision.topic_id
                            && event.invariant_id == revision.invariant_id =>
                    {
                        version = 1
                    }
                    DomainEvent::TopicInvariantRevised(event)
                        if event.topic_id == revision.topic_id
                            && event.invariant_id == revision.invariant_id
                            && version > 0 =>
                    {
                        version += 1
                    }
                    _ => {}
                }
            }
            if version < 2 {
                return Ok(None);
            }
            let Some(statement) = content.get(&revision.statement).await? else {
                return Ok(None);
            };
            Ok(Some(format!(
                "Invariant “{}” was revised to v{version}",
                excerpt(&statement)
            )))
        }
    }
}

pub(crate) async fn reasons(
    viewer: Uuid,
    snapshot: &WorkbenchSnapshot,
    content: &dyn ContentStorePort,
    causes: &[ContextCause],
) -> Result<Vec<String>, WorkbenchError> {
    let mut result = Vec::with_capacity(causes.len());
    for cause in causes {
        let reason = if cause.valid {
            resolve(viewer, snapshot, content, &cause.cause).await?
        } else {
            None
        };
        result.push(reason.unwrap_or_else(|| GENERIC_REASON.into()));
    }
    Ok(result)
}
