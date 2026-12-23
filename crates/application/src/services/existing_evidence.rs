// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Existing evidence an automatic question may be judged already covered by:
//! the materials the owner can read now and the owner's own current
//! understanding check. Pure over one workbench snapshot and its fold.
//!
//! Only these two kinds exist. Another member's understanding check, a check
//! of an older topic version or an invalidated one, a withdrawn, lost, deleted
//! or unreadable material and an older material version are never evidence.
//! The model names what it judged sufficient by the handles the prompt gave
//! it; [`verify`] judges each named item again on the snapshot taken right
//! before the recording.

use ideapot_domain::automatic_questions::CoveringEvidence;
use ideapot_kernel::hashchain::EventId;
use std::collections::{BTreeMap, BTreeSet};

use super::access::AccessService;
use super::workbench::Fold;
use crate::{ports::AccessReadPort, ContentRef, DomainEvent, Uuid, WorkbenchSnapshot};

/// Most materials one prompt offers, newest registered first.
const MAX_MATERIALS: usize = 8;

/// One piece of evidence a prompt may carry, before any text is read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EvidenceOffer {
    pub evidence: CoveringEvidence,
    pub handle: String,
    pub label: &'static str,
    /// The stored contents the prompt renders, in order. The first is the
    /// primary one: the offer counts as offered when it reached the provider.
    pub refs: Vec<ContentRef>,
    /// The event that recorded these contents.
    pub event_id: EventId,
}

/// The handle the prompt gives an item and the model names it by.
pub(crate) fn handle(evidence: &CoveringEvidence) -> String {
    match evidence {
        CoveringEvidence::Material {
            material_id,
            version,
        } => format!("material:{material_id}:{version}"),
        CoveringEvidence::UnderstandingCheck { alignment_id, .. } => {
            format!("understanding-check:{alignment_id}")
        }
    }
}

fn material_ready(
    owner: Uuid,
    snapshot: &WorkbenchSnapshot,
    fold: &Fold,
    material_id: Uuid,
    version: u64,
) -> bool {
    fold.materials.get(&material_id).is_some_and(|material| {
        material.registration.topic_id == snapshot.access.facts.topic_id
            && material.version == version
            && !material.ai_excluded()
            && AccessService::<dyn AccessReadPort>::material_visible(
                owner,
                snapshot,
                &material.registration,
            )
    })
}

/// The owner's own checks of the current topic version that no later event
/// invalidated, in ledger order.
fn current_checks(
    owner: Uuid,
    snapshot: &WorkbenchSnapshot,
) -> Vec<(&crate::AlignmentRecorded, EventId)> {
    let topic = snapshot.access.facts.topic_id;
    let invalidated: BTreeSet<Uuid> = snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::AlignmentInvalidated(event)
                if event.topic_id == topic && event.member == owner =>
            {
                Some(event.alignment_id)
            }
            _ => None,
        })
        .collect();
    snapshot
        .events
        .iter()
        .filter_map(|recorded| match &recorded.event {
            DomainEvent::AlignmentRecorded(event)
                if event.topic_id == topic
                    && event.member == owner
                    && event.topic_version == snapshot.access.facts.version
                    && !invalidated.contains(&event.alignment_id) =>
            {
                Some((event, recorded.header.event_id))
            }
            _ => None,
        })
        .collect()
}

/// Everything the owner's prompt may offer now: the readable current
/// materials and the owner's latest current understanding check.
pub(crate) fn offers(owner: Uuid, snapshot: &WorkbenchSnapshot, fold: &Fold) -> Vec<EvidenceOffer> {
    let mut recorded_at: BTreeMap<(Uuid, u64), EventId> = BTreeMap::new();
    for recorded in &snapshot.events {
        match &recorded.event {
            DomainEvent::MaterialRegistered(event) => {
                recorded_at.insert((event.material_id, 1), recorded.header.event_id);
            }
            DomainEvent::MaterialRevised(event) => {
                recorded_at.insert((event.material_id, event.version), recorded.header.event_id);
            }
            _ => {}
        }
    }
    let mut materials: Vec<_> = fold
        .materials
        .iter()
        .filter(|(id, material)| material_ready(owner, snapshot, fold, **id, material.version))
        .collect();
    materials.sort_by_key(|(id, material)| (std::cmp::Reverse(material.registered_at), **id));
    let mut result: Vec<EvidenceOffer> = materials
        .into_iter()
        .filter_map(|(id, material)| {
            let evidence = CoveringEvidence::Material {
                material_id: *id,
                version: material.version,
            };
            let event_id = *recorded_at.get(&(*id, material.version))?;
            Some(EvidenceOffer {
                handle: handle(&evidence),
                evidence,
                label: "Material",
                refs: vec![material.body.clone(), material.registration.title.clone()],
                event_id,
            })
        })
        .take(MAX_MATERIALS)
        .collect();
    if let Some((check, event_id)) = current_checks(owner, snapshot).pop() {
        let evidence = CoveringEvidence::UnderstandingCheck {
            alignment_id: check.alignment_id,
            topic_version: check.topic_version,
        };
        let mut refs = vec![check.reason.clone()];
        refs.extend(
            check
                .answers
                .iter()
                .filter_map(|answer| answer.answer.clone()),
        );
        // The owner's own private key-question answers are part of the check.
        if let Some(personal) = &check.personal {
            refs.extend(
                personal
                    .answers
                    .iter()
                    .filter_map(|answer| answer.answer.clone()),
            );
        }
        result.push(EvidenceOffer {
            handle: handle(&evidence),
            evidence,
            label: "Your own understanding check",
            refs,
            event_id,
        });
    }
    result
}

/// The prompt text of an offer from the bodies of its `refs`, in order: a
/// material's title and body, or a check's reason followed by its answers.
pub(crate) fn render(offer: &EvidenceOffer, bodies: &[String]) -> String {
    match offer.evidence {
        CoveringEvidence::Material { .. } => match bodies {
            [body, title] => format!("{title}\n{body}"),
            _ => String::new(),
        },
        CoveringEvidence::UnderstandingCheck { .. } => match bodies.split_first() {
            Some((reason, answers)) => {
                let mut text = format!("Reason: {reason}");
                for answer in answers {
                    text.push_str("\nAnswer: ");
                    text.push_str(answer);
                }
                text
            }
            None => String::new(),
        },
    }
}

/// The verified evidence behind the model's judgment, or `None` when it
/// judged none sufficient or any item it named fails: a handle the prompt did
/// not carry, or evidence that is no longer readable and current on this
/// snapshot. A partly valid naming never suppresses a question.
pub(crate) fn covering(
    owner: Uuid,
    snapshot: &WorkbenchSnapshot,
    fold: &Fold,
    offered: &[EvidenceOffer],
    named: &[String],
) -> Option<Vec<CoveringEvidence>> {
    if named.is_empty() {
        return None;
    }
    let mut evidence: Vec<CoveringEvidence> = Vec::new();
    for handle in named {
        let offer = offered.iter().find(|offer| offer.handle == *handle)?;
        if !verify(owner, snapshot, fold, &offer.evidence) {
            return None;
        }
        if !evidence.contains(&offer.evidence) {
            evidence.push(offer.evidence.clone());
        }
    }
    Some(evidence)
}

/// Whether `evidence` is, on this snapshot, still something the owner may rely
/// on: a readable, available material at that exact version, or the owner's
/// own check of the current topic version that nothing invalidated.
pub(crate) fn verify(
    owner: Uuid,
    snapshot: &WorkbenchSnapshot,
    fold: &Fold,
    evidence: &CoveringEvidence,
) -> bool {
    match evidence {
        CoveringEvidence::Material {
            material_id,
            version,
        } => material_ready(owner, snapshot, fold, *material_id, *version),
        CoveringEvidence::UnderstandingCheck {
            alignment_id,
            topic_version,
        } => current_checks(owner, snapshot).iter().any(|(check, _)| {
            check.alignment_id == *alignment_id && check.topic_version == *topic_version
        }),
    }
}
