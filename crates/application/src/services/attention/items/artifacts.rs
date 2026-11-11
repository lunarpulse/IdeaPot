// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Items from generated artifacts and handoff records, derived from `s0`
//! only and never stored (AD-5): a latest draft that needs review (K-A), an
//! export whose delivery is not recorded (K-P) and a delivered version that no
//! longer matches the topic (K-D).
//!
//! Every text holds numbers, versions, dates, template section headings and
//! the 7.9 item labels; never a title, a purpose, a reason, an excerpt or a
//! body, so what an item says depends on no private or derived content. The
//! judgements are the ones S-10 shows: the standing of a draft is
//! [`GeneratedInputs::standing`], the comparison of a delivered export is the
//! viewer-independent structural step of the delivery comparison, and the
//! impacts counted are the ones every current member can see. No clock is an
//! input.
//!
//! The events read are `GeneratedArtifact` and `Delivery`; a new variant of
//! either needs its own arm in the judgements these items call.

use std::collections::{BTreeMap, BTreeSet};

use ideapot_domain::delivery::DeliveryState;
use ideapot_domain::notification::AttentionCategory;
use ideapot_wire::{AttentionLinkWire, AttentionScreenWire};

use super::{impact_link, tags, AttentionError, Draft, TopicRead};
use crate::services::artifact_generated::{DraftImpact, DraftKey, DraftStanding, GeneratedInputs};
use crate::services::delivery::compare::{common_impacts, exported_drafts, DeliveredComparison};
use crate::services::delivery::pending_and_heads;
use crate::{
    ContentStorePort, DraftSection, GeneratedArtifactKind, Uuid, GENERATED_ARTIFACT_KINDS,
};

/// The latest draft of a kind that S-10 shows as needing review, with what
/// every member can see reaching it.
pub(in crate::services::attention) struct DraftReview {
    kind: GeneratedArtifactKind,
    version: u64,
    /// The draft's own event.
    event_id: Uuid,
    /// The parts a recorded change reaches, in template order.
    parts: Vec<DraftSection>,
    /// A recorded change reaches the draft but names no part.
    undetermined: bool,
    /// Whether a recorded change every member can see reaches the draft.
    reached: bool,
    /// The latest reaching change's event, else the draft's own.
    revision: Uuid,
    /// An S-09 row exists for the latest reaching change.
    s09: Option<Uuid>,
}

/// The stable fragment of a draft on S-10: its number, led by its kind for
/// every kind but the PRD.
fn draft_anchor(kind: GeneratedArtifactKind, version: u64) -> String {
    let label = GeneratedInputs::kind_label(kind);
    if kind == GeneratedArtifactKind::Prd {
        format!("artifact-draft-{version}")
    } else {
        format!("artifact-draft-{}-{version}", label.to_ascii_lowercase())
    }
}

fn artifacts_link(label: &str, anchor: String) -> AttentionLinkWire {
    AttentionLinkWire {
        label: label.into(),
        anchor,
        screen: AttentionScreenWire::Artifacts,
    }
}

fn handoff_link(label: &str, export: u64) -> AttentionLinkWire {
    AttentionLinkWire {
        label: label.into(),
        anchor: format!("handoff-record-{export}"),
        screen: AttentionScreenWire::Handoff,
    }
}

/// Whether the viewer is a current member the topic relates (a K-A
/// recipient).
pub(in crate::services::attention) fn is_related_member(read: &TopicRead<'_>) -> bool {
    let facts = &read.s0.access.facts;
    facts.members.contains(&read.viewer) && facts.related.contains(&read.viewer)
}

/// The exports of `state` this viewer may be told of, in export order: the
/// ones whose delivery they must still record (they exported them), and the
/// delivered chain heads a related member, the exporter or the confirmer
/// is told changed. A viewer who is no current member has none.
pub(in crate::services::attention) fn viewer_exports(
    read: &TopicRead<'_>,
    state: &DeliveryState,
) -> (Vec<u64>, Vec<u64>) {
    if !read.s0.access.facts.members.contains(&read.viewer) {
        return (Vec::new(), Vec::new());
    }
    let related = is_related_member(read);
    let (pending, heads) = pending_and_heads(state);
    let exporter = |export: &u64| {
        state
            .export(*export)
            .is_some_and(|record| record.exported.exported_by == read.viewer)
    };
    let owner = |export: &u64| {
        state.export(*export).is_some_and(|record| {
            record.exported.exported_by == read.viewer
                || record
                    .delivery
                    .as_ref()
                    .is_some_and(|delivery| delivery.confirmed.confirmed_by == read.viewer)
        })
    };
    (
        pending.into_iter().filter(exporter).collect(),
        heads
            .into_iter()
            .filter(|export| related || owner(export))
            .collect(),
    )
}

/// The impacts every member can see on the drafts either item kind judges,
/// derived once per read: the newest draft of each kind (for a related
/// member) and the drafts the exports in `heads` carried. Empty when neither
/// applies.
pub(in crate::services::attention) fn shared_impacts(
    read: &TopicRead<'_>,
    inputs: &GeneratedInputs,
    review: bool,
    delivery: Option<(&DeliveryState, &[u64])>,
) -> Result<Vec<DraftImpact>, AttentionError> {
    let generated = inputs.generated();
    let mut keys: BTreeSet<DraftKey> = BTreeSet::new();
    if review {
        keys.extend(GENERATED_ARTIFACT_KINDS.into_iter().filter_map(|kind| {
            generated
                .latest(kind)
                .map(|record| (record.generated.kind, record.generated.version))
        }));
    }
    if let Some((state, heads)) = delivery {
        keys.extend(exported_drafts(state, heads));
    }
    if keys.is_empty() {
        return Ok(Vec::new());
    }
    Ok(common_impacts(read.s0, generated, &keys)?)
}

/// The newest draft of each kind (in kind order) that S-10 asks something of,
/// for a current related member. The judgement is S-10's own: a draft whose
/// source is unavailable has no item; any other draft has one exactly when
/// [`GeneratedInputs::needs_review`] (the `judge` behind S-10's standing and
/// `pending` parts) says so over the `impacts` every member can see. A failed
/// judgement fails the read.
pub(in crate::services::attention) async fn drafts_needing_review(
    read: &TopicRead<'_>,
    inputs: &GeneratedInputs,
    content: &dyn ContentStorePort,
    impacts: &[DraftImpact],
) -> Result<Vec<DraftReview>, AttentionError> {
    if !is_related_member(read) {
        return Ok(Vec::new());
    }
    let generated = inputs.generated();
    let mut shown = Vec::new();
    for kind in GENERATED_ARTIFACT_KINDS {
        let Some(record) = generated.latest(kind) else {
            continue;
        };
        if !matches!(
            inputs.standing(content, record).await?,
            DraftStanding::Unavailable
        ) && inputs.needs_review(record, impacts)
        {
            shown.push(record);
        }
    }
    Ok(shown
        .into_iter()
        .map(|record| {
            let key = (record.generated.kind, record.generated.version);
            let reaching: Vec<_> = impacts
                .iter()
                .filter(|impact| impact.key() == key)
                .collect();
            let newest = reaching.iter().max_by_key(|impact| impact.position());
            DraftReview {
                kind: key.0,
                version: key.1,
                event_id: record.event_id,
                parts: reaching
                    .iter()
                    .filter_map(|impact| impact.part)
                    .collect::<BTreeSet<_>>()
                    .into_iter()
                    .collect(),
                undetermined: reaching.iter().any(|impact| impact.part.is_none()),
                reached: !reaching.is_empty(),
                revision: newest.map_or(record.event_id, |impact| impact.event_id),
                s09: newest
                    .filter(|impact| impact.row().is_some())
                    .map(|impact| impact.event_id),
            }
        })
        .collect())
}

/// K-A: one item per latest draft that needs review.
pub(in crate::services::attention) fn artifact_items(
    read: &TopicRead<'_>,
    drafts: &[DraftReview],
) -> Result<Vec<Draft>, AttentionError> {
    let mut items = Vec::new();
    for draft in drafts {
        let kind = GeneratedInputs::kind_label(draft.kind);
        let n = draft.version;
        let reason = if draft.reached {
            let mut parts: Vec<&str> = draft
                .parts
                .iter()
                .map(|section| crate::services::artifact_generated::section_heading(*section))
                .collect();
            if draft.undetermined {
                parts.push("an undetermined part");
            }
            format!(
                "{kind} draft v{n} needs review. Recorded changes since it was generated reach: {}.",
                parts.join(", ")
            )
        } else {
            format!("{kind} draft v{n} needs review. A source it was generated from changed since.")
        };
        let since = read
            .event_time(draft.revision)
            .ok_or(AttentionError::Storage)?;
        let mut item = read.draft(
            tags::ARTIFACT_DRAFT_REVIEW_NEEDED,
            AttentionCategory::ChangesAffectingMe,
            draft.event_id,
            draft.revision,
            since,
            [
                reason,
                format!(
                    "It is the latest {kind} draft of this topic. It is a draft, not the team's agreement or the official content, and it describes an earlier context until it is updated."
                ),
                "Compare the affected parts with the current context, then update the draft or generate a new one."
                    .into(),
            ],
        );
        item.links = vec![artifacts_link(
            "Open the draft (S-10)",
            draft_anchor(draft.kind, n),
        )];
        if let Some(source) = draft.s09 {
            item.links.push(impact_link(read, Some(source)));
        }
        items.push(item);
    }
    Ok(items)
}

/// K-P and K-D for the exports of `state`, in export order: the exporter's
/// pending confirmation and, for the delivered head of each chain whose
/// comparison holds a change, the change for the related members and the
/// export's own people. `compared` holds the structural comparison of the
/// heads only.
pub(in crate::services::attention) fn delivery_items(
    read: &TopicRead<'_>,
    state: &DeliveryState,
    pending: &[u64],
    compared: &BTreeMap<u64, DeliveredComparison>,
) -> Result<Vec<Draft>, AttentionError> {
    let facts = &read.s0.access.facts;
    if !facts.members.contains(&read.viewer) {
        return Ok(Vec::new());
    }
    let related = facts.related.contains(&read.viewer);
    let mut items = Vec::new();
    for export in pending {
        let record = state.export(*export).ok_or(AttentionError::Storage)?;
        let exported = &record.exported;
        if exported.exported_by != read.viewer {
            continue;
        }
        let at = format!("Topic v{}", exported.topic_version);
        let reason = match record.previous_export {
            Some(previous) => format!(
                "You exported Export {export}, a re-delivery of Export {previous}, at {at}; its delivery is not recorded."
            ),
            None => format!(
                "You exported Export {export} at {at}; its delivery is not recorded."
            ),
        };
        let mut item = read.draft(
            tags::DELIVERY_CONFIRMATION_PENDING,
            AttentionCategory::ChangesAffectingMe,
            record.event_id,
            record.event_id,
            record.recorded_at_micros,
            [
                reason,
                "Exported is not delivered. IdeaPot does not send the file and does not know whether the recipient has it."
                    .into(),
                "If you gave this file to the recipient, record its delivery. If you did not, nothing else is needed."
                    .into(),
            ],
        );
        item.links = vec![handoff_link("Record the delivery (S-10)", *export)];
        items.push(item);
    }
    for (export, comparison) in compared {
        let record = state.export(*export).ok_or(AttentionError::Storage)?;
        let delivery = record.delivery.as_ref().ok_or(AttentionError::Storage)?;
        if comparison.changes.is_empty() {
            continue;
        }
        let owner = record.exported.exported_by == read.viewer
            || delivery.confirmed.confirmed_by == read.viewer;
        if !related && !owner {
            continue;
        }
        // The comparison is dated by the event of its latest change: its
        // identity is the key's revision (a new change, even one that reads
        // as an old sentence, is a new item) and its time the item's.
        let latest = comparison
            .latest_change()
            .and_then(|position| read.s0.events.get(position))
            .ok_or(AttentionError::Storage)?;
        let date = super::super::civil_date(
            delivery
                .confirmed
                .delivered_on_micros
                .div_euclid(super::super::DAY_MICROS),
        );
        let mut item = read.draft(
            tags::DELIVERED_VERSION_CHANGED,
            AttentionCategory::ChangesAffectingMe,
            record.event_id,
            latest.header.event_id,
            latest.header.recorded_at,
            [
                format!(
                    "Export {export}, delivered on {date}, no longer matches the topic: {} changed since delivery.",
                    comparison.changed_items().join(", ")
                ),
                "The recipient still has the delivered version. IdeaPot did not notify anyone outside and cannot recall or change copies already given."
                    .into(),
                "Review the changes in the delivery record. If the recipient needs the current version, prepare a re-delivery; nothing is sent automatically."
                    .into(),
            ],
        );
        item.links = vec![handoff_link("Open the delivery record (S-10)", *export)];
        items.push(item);
    }
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_draft_anchor_keeps_the_prd_number_and_leads_other_kinds_with_their_kind() {
        assert_eq!(
            draft_anchor(GeneratedArtifactKind::Prd, 2),
            "artifact-draft-2"
        );
        assert_eq!(
            draft_anchor(GeneratedArtifactKind::Architecture, 1),
            "artifact-draft-architecture-1"
        );
    }
}
