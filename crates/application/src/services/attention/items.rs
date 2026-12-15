// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Pure derivation of attention items from facts the viewer may already read.

use std::collections::{BTreeMap, BTreeSet};

use ideapot_domain::{
    claim::{ClientStatementCitation, EpistemicState, ObjectionStatus, RelationKind},
    client_relay::{
        client_relay_stream_id, ClientRelayEvent, ClientRelayState, ClientReviewOutcome,
    },
    expert_exchange::ExpertExchangeStatus,
    notification::{AttentionCategory, AttentionItemKey},
};
use ideapot_kernel::sha2::{Digest, Sha256};
use ideapot_wire::{
    AttentionLinkWire, AttentionPremiseWire, AttentionScreenWire, ClaimReviewNeedWire, ClaimWire,
    TopicAgreementWire, TopicUnderstandingWire, TopicWorkbenchWire,
};

use super::AttentionError;
use crate::services::{
    access::AccessService,
    context_reason, impact,
    official::CurrentOfficial,
    workbench::{handle, objection_models, state_label, Fold},
};
use crate::{AccessReadPort, ContentStorePort, DomainEvent, Uuid, WorkbenchSnapshot};

pub(super) mod artifacts;
pub(super) mod connector;
pub(super) mod tags;

// ── Item vocabulary ──────────────────────────────────────────────────────────

/// One computed item before settings and ordering are applied.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Draft {
    pub(super) key: AttentionItemKey,
    pub(super) category: AttentionCategory,
    pub(super) topic_id: Uuid,
    pub(super) topic_title: String,
    pub(super) reason: String,
    pub(super) impact: String,
    pub(super) action: String,
    pub(super) premise: Option<AttentionPremiseWire>,
    pub(super) conditions: Option<String>,
    pub(super) links: Vec<AttentionLinkWire>,
    pub(super) since_micros: i64,
    /// The viewer's own record no longer counts at the current version (an
    /// outdated understanding check, a statement on an earlier version): the
    /// list puts these first. Display order only, never on the wire.
    pub(super) redo: bool,
}

fn item_key(kind: &str, topic: Uuid, subject: Uuid, revision: Uuid) -> AttentionItemKey {
    let mut hasher = Sha256::new();
    hasher.update(b"attention-item-v1");
    hasher.update(kind.as_bytes());
    hasher.update([0u8]);
    hasher.update(topic.as_bytes());
    hasher.update(subject.as_bytes());
    hasher.update(revision.as_bytes());
    AttentionItemKey(hasher.finalize().into())
}

fn link(label: &str, anchor: String) -> AttentionLinkWire {
    AttentionLinkWire {
        label: label.into(),
        anchor,
        screen: AttentionScreenWire::Topic,
    }
}

/// The S-09 row anchor (`impact-change-v{t}`) of the change made by `source`,
/// an event the viewer's `s0` already holds. Computed from `s0`; never an
/// extra read.
fn impact_anchor(read: &TopicRead<'_>, source: Option<Uuid>) -> Option<String> {
    source.and_then(|source| {
        impact::change_anchor(read.viewer, read.s0, read.premise_changes, source)
    })
}

/// The S-09 link appended after an item's own links: the row of the change
/// made by `source`, else the impact review's heading.
fn impact_link(read: &TopicRead<'_>, source: Option<Uuid>) -> AttentionLinkWire {
    impact_link_to(impact_anchor(read, source).unwrap_or_else(|| "impact-review".into()))
}

fn impact_link_to(anchor: String) -> AttentionLinkWire {
    AttentionLinkWire {
        label: "Review the impact".into(),
        anchor,
        screen: AttentionScreenWire::Impact,
    }
}

/// A handle that is a current member's, else the generic word. Never an id.
fn member_name(snapshot: &WorkbenchSnapshot, id: Uuid, fallback: &str) -> String {
    if snapshot.access.facts.members.contains(&id) {
        handle(snapshot, id)
    } else {
        fallback.into()
    }
}

fn conditional(state: &str) -> bool {
    matches!(state, "Conditional assumption" | "If premise")
}

fn claim_premise(claim: &ClaimWire) -> Option<AttentionPremiseWire> {
    conditional(&claim.state).then(|| AttentionPremiseWire {
        state: claim.state.clone(),
        previous_state: None,
        condition: claim.condition.clone(),
    })
}

/// Everything one topic read needs, fixed before any item is computed.
pub(super) struct TopicRead<'a> {
    pub(super) viewer: Uuid,
    pub(super) topic_id: Uuid,
    pub(super) title: String,
    /// The topic as first read; all lookups of event ids use this one.
    pub(super) s0: &'a WorkbenchSnapshot,
    /// The topic as last read; the final authorization.
    pub(super) s2: &'a crate::TopicAccessSnapshot,
    /// Verified premise changes of `s0`, folded once per topic read.
    pub(super) premise_changes: &'a [crate::RecordedPremiseChange],
    pub(super) reconsiderations:
        &'a ideapot_domain::agreement::reconsideration::ReconsiderationState,
    pub(super) workbench: &'a TopicWorkbenchWire,
    pub(super) understanding: &'a TopicUnderstandingWire,
    pub(super) agreement: &'a TopicAgreementWire,
    pub(super) agreement_member_ids: &'a [Uuid],
}

impl TopicRead<'_> {
    fn draft(
        &self,
        kind: &str,
        category: AttentionCategory,
        subject: Uuid,
        revision: Uuid,
        since_micros: i64,
        texts: [String; 3],
    ) -> Draft {
        let [reason, impact, action] = texts;
        Draft {
            key: item_key(kind, self.topic_id, subject, revision),
            category,
            topic_id: self.topic_id,
            topic_title: self.title.clone(),
            reason,
            impact,
            action,
            premise: None,
            conditions: None,
            links: Vec::new(),
            since_micros,
            redo: false,
        }
    }

    fn event_time(&self, event_id: Uuid) -> Option<i64> {
        self.s0
            .events
            .iter()
            .find(|record| record.header.event_id == event_id)
            .map(|record| record.header.recorded_at)
    }
}

// ── Category 1: expert requests ──────────────────────────────────────────────

pub(super) struct ExpertInputs {
    pub(super) incoming: Vec<crate::IncomingExpertRequest>,
    pub(super) sent: Vec<crate::SentExpertRequest>,
}

pub(super) fn expert_items(read: &TopicRead<'_>, inputs: &ExpertInputs) -> Vec<Draft> {
    let category = AttentionCategory::ExpertRequests;
    let mut items = Vec::new();
    for request in &inputs.incoming {
        if request.response.is_some()
            || !AccessService::<dyn AccessReadPort>::expert_request_visible(
                read.viewer,
                &read.s2.facts,
                request.requester_id,
                read.viewer,
            )
        {
            continue;
        }
        let requester = member_name(read.s0, request.requester_id, "the requester");
        let mut item = read.draft(
            tags::INCOMING_REQUEST,
            category,
            request.request_id,
            request.request_id,
            request.dispatched_at_micros,
            [
                format!("{requester} asked you a clarification question."),
                format!("{requester} is waiting for your answer."),
                format!("Answer it or tell {requester} you cannot answer."),
            ],
        );
        item.links = vec![link(
            "Open the request",
            format!("incoming-expert-question-{}", request.request_id),
        )];
        items.push(item);
    }
    for sent in &inputs.sent {
        let recipient_id = sent.summary.recipient_id;
        let request_id = sent.summary.request_id;
        let anchor = format!("sent-expert-question-{request_id}");
        if let Some(response) = &sent.response {
            let answered = match response.status {
                ExpertExchangeStatus::Answered => true,
                ExpertExchangeStatus::Declined => false,
                _ => continue,
            };
            if !response.available
                || !AccessService::<dyn AccessReadPort>::expert_response_visible(
                    read.viewer,
                    &read.s2.facts,
                    read.viewer,
                    recipient_id,
                )
            {
                continue;
            }
            let expert = member_name(read.s0, recipient_id, "the expert");
            let since = response
                .responded_at_micros
                .or(sent.summary.dispatched_at_micros)
                .unwrap_or(sent.summary.recorded_at_micros);
            let (kind, texts) = if answered {
                (
                    tags::EXPERT_ANSWER_RECEIVED,
                    [
                        format!("{expert} answered your request."),
                        "An expert answer is available to you. It is not your understanding check."
                            .to_string(),
                        "Read the answer.".to_string(),
                    ],
                )
            } else {
                (
                    tags::EXPERT_DECLINE_RECEIVED,
                    [
                        format!("{expert} could not answer your request."),
                        "Your request has no answer.".to_string(),
                        "Ask someone else if you still need an answer.".to_string(),
                    ],
                )
            };
            let mut item = read.draft(kind, category, request_id, request_id, since, texts);
            item.links = vec![link("Open your request", anchor)];
            items.push(item);
        } else if sent.summary.status == ideapot_domain::ai_session::ExpertRequestStatus::Unresolved
            && sent.summary.blocked_by.is_none()
        {
            let recipient = member_name(read.s0, recipient_id, "the recipient");
            let mut item = read.draft(
                tags::UNSENT_REQUEST,
                category,
                request_id,
                request_id,
                sent.summary.recorded_at_micros,
                [
                    format!("Your request to {recipient} was saved but not sent."),
                    format!("{recipient} has not received it."),
                    "Send it from your private session.".to_string(),
                ],
            );
            item.links = vec![link("Open your request", anchor)];
            items.push(item);
        }
    }
    items
}

// ── Category 2: changes that affect the viewer ───────────────────────────────

/// The first topic-stream event after `version`, else the latest one.
fn topic_event_after(snapshot: &WorkbenchSnapshot, version: u64) -> Option<(Uuid, i64)> {
    let topic = snapshot.access.facts.topic_id;
    let mut count = 0u64;
    let mut latest = None;
    for record in &snapshot.events {
        if record.header.stream_id != topic {
            continue;
        }
        count += 1;
        latest = Some((record.header.event_id, record.header.recorded_at));
        if count > version {
            return latest;
        }
    }
    latest
}

/// The source event of the first recorded cause after the viewer's own
/// statement at `version` (C4's S-09 row), if any.
fn statement_cause(read: &TopicRead<'_>, version: u64) -> Option<Uuid> {
    context_reason::causes_since(read.viewer, read.s0, read.premise_changes, version, None)
        .first()
        .map(|cause| cause.event_id())
}

pub(super) fn understanding_item(read: &TopicRead<'_>) -> Option<Draft> {
    let check = read
        .understanding
        .my_checks
        .iter()
        .max_by_key(|check| (check.recorded_at_micros, check.topic_version))?;
    if !(check.context_changed || check.invalidation.is_some()) {
        return None;
    }
    let causes = context_reason::causes_since(
        read.viewer,
        read.s0,
        read.premise_changes,
        check.topic_version,
        Some(check.alignment_id),
    );
    let cause = causes.last().map(|cause| cause.event_id()).or_else(|| {
        read.s0
            .events
            .iter()
            .rev()
            .find_map(|record| match &record.event {
                DomainEvent::AlignmentInvalidated(event)
                    if event.alignment_id == check.alignment_id =>
                {
                    Some(record.header.event_id)
                }
                _ => None,
            })
    });
    let (revision, since) = match cause.and_then(|id| read.event_time(id).map(|at| (id, at))) {
        Some(found) => found,
        None => topic_event_after(read.s0, check.topic_version)?,
    };
    let changes = check.invalidation_reasons.len().max(1);
    let mut item = read.draft(
        tags::UNDERSTANDING_OUTDATED,
        AttentionCategory::ChangesAffectingMe,
        check.alignment_id,
        revision,
        since,
        [
            format!(
                "The topic changed after your understanding check at Topic v{} ({changes} change(s)).",
                check.topic_version
            ),
            "Your understanding check is no longer current.".to_string(),
            format!(
                "Check your understanding again at Topic v{}.",
                read.understanding.topic_version
            ),
        ],
    );
    item.links = vec![
        link("Open understanding and stance", "understanding".into()),
        impact_link(read, causes.last().map(|cause| cause.event_id())),
    ];
    item.redo = true;
    Some(item)
}

pub(super) fn claim_review_items(
    read: &TopicRead<'_>,
    fold: &Fold,
    allowed: &BTreeSet<Uuid>,
) -> Vec<Draft> {
    let mut items = Vec::new();
    for claim in &read.workbench.claims {
        let Some(refs) = fold.claims.get(&claim.claim_id) else {
            continue;
        };
        if refs.current.contributor != read.viewer {
            continue;
        }
        let Some(need) = read.workbench.claim_review_need(claim) else {
            continue;
        };
        let change = match need {
            ClaimReviewNeedWire::CitedClientStatementChanged => {
                cited_statement_change(read, claim, refs.current.interprets.as_deref())
            }
            ClaimReviewNeedWire::LinkedMeaningCorrected => linked_meaning_change(read, claim),
            ClaimReviewNeedWire::CitedEvidenceChanged
            | ClaimReviewNeedWire::EvidenceUnavailable
            | ClaimReviewNeedWire::PrivateMaterialRevised => {
                let cited: BTreeSet<Uuid> = refs
                    .current
                    .evidence
                    .iter()
                    .map(|citation| citation.material_id)
                    .filter(|id| allowed.contains(id))
                    .collect();
                read.s0.events.iter().rev().find_map(|record| {
                    let material = match &record.event {
                        DomainEvent::MaterialRevised(event) => event.material_id,
                        DomainEvent::MaterialWithdrawn(event) => event.material_id,
                        DomainEvent::MaterialAccessLost(event) => event.material_id,
                        _ => return None,
                    };
                    cited
                        .contains(&material)
                        .then_some((record.header.event_id, record.header.recorded_at))
                })
            }
        };
        let recorded = || {
            read.s0
                .events
                .iter()
                .rev()
                .find_map(|record| match &record.event {
                    DomainEvent::ClaimRecorded(event) if event.claim_id == claim.claim_id => {
                        Some((record.header.event_id, record.header.recorded_at))
                    }
                    _ => None,
                })
        };
        // Without a change event or the recording there is no fact to key the
        // item on: skip it rather than invent a key.
        let Some((revision, since)) = change.or_else(recorded) else {
            continue;
        };
        let reason = match need {
            ClaimReviewNeedWire::CitedEvidenceChanged => {
                "Evidence you cited changed after you recorded this claim."
            }
            ClaimReviewNeedWire::EvidenceUnavailable => {
                "Evidence you cited was withdrawn or became unavailable."
            }
            ClaimReviewNeedWire::PrivateMaterialRevised => {
                "Your Only-me material cited here was revised."
            }
            ClaimReviewNeedWire::CitedClientStatementChanged => {
                "A client statement your claim interprets was corrected or superseded."
            }
            ClaimReviewNeedWire::LinkedMeaningCorrected => {
                "A concept meaning your claim is linked to was corrected."
            }
        };
        let mut item = read.draft(
            tags::CLAIM_REVIEW_NEEDED,
            AttentionCategory::ChangesAffectingMe,
            claim.claim_id,
            revision,
            since,
            [
                reason.into(),
                "Your claim may no longer be current.".into(),
                "Review your claim.".into(),
            ],
        );
        item.premise = claim_premise(claim);
        item.links = vec![link("Open your claim", format!("claim-{}", claim.claim_id))];
        // Only a change with an S-09 row links there: Only-me revisions,
        // withdrawals, lost locations and corrections or later statements
        // that changed no context advance no topic version, so they have no
        // row and get no link (no heading fallback for C2).
        if let Some(anchor) = impact_anchor(read, change.map(|(event_id, _)| event_id)) {
            item.links.push(impact_link_to(anchor));
        }
        items.push(item);
    }
    items
}

/// The newest correction of a concept meaning the claim is still linked to
/// at an earlier version (the S-02 `meaning_corrections` of the claim), on
/// this topic's concept stream: `(event id, recorded at)` keying a
/// `LinkedMeaningCorrected` item. Computed from `s0` only.
fn linked_meaning_change(read: &TopicRead<'_>, claim: &ClaimWire) -> Option<(Uuid, i64)> {
    let stream_id = ideapot_domain::concept::concept_stream_id(read.topic_id);
    read.s0.events.iter().rev().find_map(|record| {
        if record.header.stream_id != stream_id {
            return None;
        }
        match &record.event {
            DomainEvent::Concept(ideapot_domain::concept::ConceptEvent::MeaningCorrected(
                event,
            )) if event.topic_id == read.topic_id
                && claim.meaning_corrections.iter().any(|linked| {
                    linked.concept == event.concept && linked.meaning == event.meaning
                }) =>
            {
                Some((record.header.event_id, record.header.recorded_at))
            }
            _ => None,
        }
    })
}

/// The last correction of, or later client statement superseding, a client
/// statement the claim currently interprets, on this topic's relay stream:
/// `(event id, recorded at)` keying a `CitedClientStatementChanged` item.
/// Statements are matched by entity id for corrections and by S-11 number
/// for later statements; computed from `s0` only.
fn cited_statement_change(
    read: &TopicRead<'_>,
    claim: &ClaimWire,
    interprets: Option<&[ClientStatementCitation]>,
) -> Option<(Uuid, i64)> {
    let ids: BTreeSet<Uuid> = interprets
        .unwrap_or_default()
        .iter()
        .map(|citation| citation.statement_id)
        .collect();
    let numbers: BTreeSet<u64> = claim
        .interprets
        .iter()
        .map(|citation| citation.statement)
        .collect();
    let stream_id = client_relay_stream_id(read.topic_id);
    read.s0.events.iter().rev().find_map(|record| {
        if record.header.stream_id != stream_id {
            return None;
        }
        let changed = match &record.event {
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementCorrected(event)) => {
                event.topic_id == read.topic_id && ids.contains(&event.statement_id)
            }
            DomainEvent::ClientRelay(ClientRelayEvent::ClientStatementRecorded(event)) => {
                event.topic_id == read.topic_id
                    && event
                        .supersedes
                        .is_some_and(|superseded| numbers.contains(&superseded))
            }
            _ => false,
        };
        changed.then_some((record.header.event_id, record.header.recorded_at))
    })
}

pub(super) fn objection_items(
    read: &TopicRead<'_>,
    fold: &Fold,
    allowed: &BTreeSet<Uuid>,
) -> Vec<Draft> {
    let models: BTreeMap<Uuid, _> = objection_models(read.s0, allowed)
        .into_iter()
        .map(|model| (model.objection_id, model))
        .collect();
    let mut items = Vec::new();
    for claim in &read.workbench.claims {
        let Some(refs) = fold.claims.get(&claim.claim_id) else {
            continue;
        };
        for objection in &claim.objections {
            let Some(model) = models.get(&objection.objection_id) else {
                continue;
            };
            let raiser = member_name(read.s0, model.raised_by, "a member");
            match model.status {
                // C3: the contributor's review of an objection raised by someone else.
                ObjectionStatus::Reviewing
                    if refs.current.contributor == read.viewer
                        && model.raised_by != read.viewer =>
                {
                    let mut item = read.draft(
                        tags::OBJECTION_ON_YOUR_CLAIM,
                        AttentionCategory::ChangesAffectingMe,
                        model.objection_id,
                        model.raised_event_id,
                        model.raised_at_micros,
                        [
                            format!("{raiser} raised an objection to your claim."),
                            "Your claim is under review.".into(),
                            "Respond to the objection.".into(),
                        ],
                    );
                    item.premise = claim_premise(claim);
                    item.links = vec![link(
                        "Open the objection",
                        format!("claim-{}", claim.claim_id),
                    )];
                    items.push(item);
                }
                // D1: a disagreement the members could not settle.
                ObjectionStatus::Unresolved => {
                    let Some(resolution) = model
                        .resolutions
                        .iter()
                        .rev()
                        .find(|resolution| resolution.status == ObjectionStatus::Unresolved)
                    else {
                        continue;
                    };
                    let mut item = read.draft(
                        tags::UNRESOLVED_OBJECTION,
                        AttentionCategory::DissentAndPremises,
                        model.objection_id,
                        resolution.event_id,
                        resolution.recorded_at_micros,
                        [
                            format!("An objection by {raiser} remains unresolved."),
                            "Members disagree about this claim.".into(),
                            "Read the objection before relying on this claim.".into(),
                        ],
                    );
                    item.premise = claim_premise(claim);
                    item.links = vec![link(
                        "Open the objection",
                        format!("claim-{}", claim.claim_id),
                    )];
                    items.push(item);
                }
                _ => {}
            }
        }
    }
    items
}

/// C4: the viewer's own statement on the current wording no longer counts.
pub(super) fn statement_item(read: &TopicRead<'_>) -> Option<Draft> {
    let decision = read.agreement.decision.as_ref()?;
    let own = read
        .agreement
        .related_members
        .iter()
        .find(|member| member.is_viewer)?
        .statement
        .as_ref()?;
    if own.topic_version >= read.agreement.topic_version {
        return None;
    }
    let (statement_event, _) =
        read.s0
            .events
            .iter()
            .rev()
            .find_map(|record| match &record.event {
                DomainEvent::DecisionStatementRecorded(event)
                    if event.member == read.viewer
                        && event.wording_version == decision.wording_version =>
                {
                    Some((record.header.event_id, event.topic_version))
                }
                _ => None,
            })?;
    let (_, since) = topic_event_after(read.s0, own.topic_version)?;
    let mut item = read.draft(
        tags::STATEMENT_NOT_CURRENT,
        AttentionCategory::ChangesAffectingMe,
        read.topic_id,
        statement_event,
        since,
        [
            format!(
                "The topic changed after your decision statement at Topic v{}.",
                own.topic_version
            ),
            "Your statement no longer counts toward consensus.".into(),
            format!(
                "State your position again at Topic v{}.",
                read.agreement.topic_version
            ),
        ],
    );
    item.links = vec![
        link("Open decision and consensus", "decision".into()),
        impact_link(read, statement_cause(read, own.topic_version)),
    ];
    item.redo = true;
    Some(item)
}

// ── Category 3: dissent and conditional premises ─────────────────────────────

pub(super) fn dispute_items(read: &TopicRead<'_>, fold: &Fold) -> Vec<Draft> {
    let mut items = Vec::new();
    let visible = |id: Uuid| {
        read.workbench
            .claims
            .iter()
            .any(|claim| claim.claim_id == id)
    };
    for relation in &read.workbench.relations {
        if relation.kind != "Disputes"
            || !visible(relation.claim_id)
            || !visible(relation.related_claim_id)
        {
            continue;
        }
        let Some((event_id, at, recorded_by)) =
            read.s0
                .events
                .iter()
                .rev()
                .find_map(|record| match &record.event {
                    DomainEvent::ClaimRelated(event)
                        if event.kind == RelationKind::Disputes
                            && event.claim_id == relation.claim_id
                            && event.related_claim_id == relation.related_claim_id =>
                    {
                        Some((
                            record.header.event_id,
                            record.header.recorded_at,
                            event.recorded_by,
                        ))
                    }
                    _ => None,
                })
        else {
            continue;
        };
        // The member who recorded the relation is not told of it.
        if recorded_by == read.viewer {
            continue;
        }
        let contributor = fold
            .claims
            .get(&relation.claim_id)
            .map(|refs| member_name(read.s0, refs.current.contributor, "a member"))
            .unwrap_or_else(|| "a member".into());
        let mut item = read.draft(
            tags::CLAIM_DISPUTE,
            AttentionCategory::DissentAndPremises,
            relation.claim_id,
            event_id,
            at,
            [
                format!("A claim by {contributor} disputes another claim."),
                "The two claims are in unresolved dispute.".into(),
                "Read both claims.".into(),
            ],
        );
        item.links = vec![
            link(
                "Open the disputing claim",
                format!("claim-{}", relation.claim_id),
            ),
            link(
                "Open the disputed claim",
                format!("claim-{}", relation.related_claim_id),
            ),
        ];
        items.push(item);
    }
    items
}

pub(super) fn dissent_items(read: &TopicRead<'_>) -> Vec<Draft> {
    let Some(decision) = read.agreement.decision.as_ref() else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for (member, member_id) in read
        .agreement
        .related_members
        .iter()
        .zip(read.agreement_member_ids.iter().copied())
    {
        let Some(statement) = member.statement.as_ref() else {
            continue;
        };
        if member.is_viewer
            || statement.position != "Dissent"
            || statement.wording_version != decision.wording_version
        {
            continue;
        }
        let Some(event_id) = read
            .s0
            .events
            .iter()
            .rev()
            .find_map(|record| match &record.event {
                DomainEvent::DecisionStatementRecorded(event)
                    if event.member == member_id
                        && event.wording_version == decision.wording_version =>
                {
                    Some(record.header.event_id)
                }
                _ => None,
            })
        else {
            continue;
        };
        let mut item = read.draft(
            tags::DECISION_DISSENT,
            AttentionCategory::DissentAndPremises,
            event_id,
            event_id,
            statement.recorded_at_micros,
            [
                format!(
                    "{} dissents from decision wording v{}.",
                    member.handle, decision.wording_version
                ),
                "There is no consensus on this wording.".into(),
                "Read the dissent before stating or relying on the decision.".into(),
            ],
        );
        item.links = vec![link("Open decision and consensus", "decision".into())];
        items.push(item);
    }
    items
}

/// D5: the current wording changed the decision's conditions.
pub(super) fn conditions_item(read: &TopicRead<'_>) -> Option<Draft> {
    let decision = read.agreement.decision.as_ref()?;
    let earlier = decision.earlier_versions.first()?;
    if decision.conditions == earlier.conditions {
        return None;
    }
    let related = read.agreement.viewer_related;
    let stated = read
        .agreement
        .related_members
        .iter()
        .any(|member| member.is_viewer && member.statement.is_some());
    if related && stated {
        return None;
    }
    let revised = read
        .s0
        .events
        .iter()
        .rev()
        .find_map(|record| match &record.event {
            DomainEvent::DecisionRevised(event)
                if event.wording_version == decision.wording_version =>
            {
                Some(record.header.event_id)
            }
            _ => None,
        })?;
    let mut item = read.draft(
        tags::DECISION_CONDITIONS_CHANGED,
        AttentionCategory::DissentAndPremises,
        read.topic_id,
        revised,
        decision.recorded_at_micros,
        [
            format!(
                "The conditions of decision wording v{} changed.",
                decision.wording_version
            ),
            "Statements on earlier wording do not apply.".into(),
            if related {
                "Review the conditions and state your position.".into()
            } else {
                "Review the conditions.".into()
            },
        ],
    );
    // An empty string means the current wording has no conditions.
    item.conditions = Some(decision.conditions.clone().unwrap_or_default());
    item.links = vec![link("Open decision and consensus", "decision".into())];
    Some(item)
}

/// D6: a linked premise changed and this viewer has not restated since.
pub(super) fn decision_premise_item(read: &TopicRead<'_>) -> Option<Draft> {
    let decision = read.agreement.decision.as_ref()?;
    let review = decision.premise_review.as_ref()?;
    if !review.review_needed {
        return None;
    }
    let last = review.changes.last()?;
    if read.agreement.viewer_related
        && read.agreement.related_members.iter().any(|member| {
            member.is_viewer
                && member.statement.as_ref().is_some_and(|statement| {
                    statement.wording_version == decision.wording_version
                        && statement.topic_version >= last.topic_version
                })
        })
    {
        return None;
    }
    let premise = decision
        .premises
        .iter()
        .find(|premise| premise.claim_id == last.premise_claim_id)?;
    let mut topic_version = 0;
    let cause = read.s0.events.iter().find_map(|record| {
        if record.header.stream_id != read.topic_id {
            return None;
        }
        topic_version += 1;
        match &record.event {
            DomainEvent::TopicContextAdvanced(event) if topic_version == last.topic_version => {
                event.cause.as_ref().filter(|cause| {
                    cause.kind == ideapot_domain::cause::ChangeCauseKind::PremiseChanged
                })
            }
            _ => None,
        }
    })?;
    let source_index = read
        .s0
        .events
        .iter()
        .position(|record| record.header.event_id == cause.event_id)?;
    let source = &read.s0.events[source_index];
    let previous_state = match &source.event {
        DomainEvent::ClaimReviewed(event) if event.claim_id == premise.claim_id => read.s0.events
            [..source_index]
            .iter()
            .rev()
            .find_map(|record| match &record.event {
                DomainEvent::ClaimReviewed(event) if event.claim_id == premise.claim_id => {
                    Some(state_label(event.state).to_owned())
                }
                DomainEvent::ClaimRecorded(event) if event.claim_id == premise.claim_id => {
                    Some(state_label(event.state).to_owned())
                }
                _ => None,
            }),
        _ => None,
    };
    let mut item = read.draft(
        tags::DECISION_PREMISE_CHANGED,
        AttentionCategory::DissentAndPremises,
        ideapot_domain::agreement::decision_stream_id(read.topic_id),
        cause.event_id,
        source.header.recorded_at,
        [
            "A premise of the decision changed — review needed.".into(),
            format!("Decision wording v{} depends on “{}”. Statements recorded before Topic v{} do not count.",
                decision.wording_version, premise.claim, last.topic_version),
            if read.agreement.viewer_related {
                "Review the premise change and state your position again.".into()
            } else { "Review the premise change.".into() },
        ],
    );
    item.premise = Some(AttentionPremiseWire {
        state: premise.state.clone(),
        previous_state,
        condition: premise.condition.clone(),
    });
    item.links = vec![
        link("Open decision and consensus", "decision".into()),
        link("Open the premise", format!("claim-{}", premise.claim_id)),
        impact_link(read, Some(cause.event_id)),
    ];
    Some(item)
}

/// An open reconsideration of the official version, for a current related
/// member who has neither confirmed at the current topic version that no
/// change is needed nor stated a position on the current wording at it.
/// Computed from `s0` only: no further snapshot and no body read.
pub(super) fn reconsideration_item(read: &TopicRead<'_>) -> Result<Option<Draft>, AttentionError> {
    let Some(open) = read.reconsiderations.open() else {
        return Ok(None);
    };
    let facts = &read.s0.access.facts;
    if !facts.members.contains(&read.viewer) || !facts.related.contains(&read.viewer) {
        return Ok(None);
    }
    let now = facts.version;
    if open.confirmation_at(read.viewer, now).is_some() {
        return Ok(None);
    }
    let restated = read.agreement.decision.as_ref().is_some_and(|decision| {
        read.agreement.related_members.iter().any(|member| {
            member.is_viewer
                && member.statement.as_ref().is_some_and(|statement| {
                    statement.wording_version == decision.wording_version
                        && statement.topic_version == now
                })
        })
    });
    if restated {
        return Ok(None);
    }
    let revision = context_reason::causes_since(
        read.viewer,
        read.s0,
        read.premise_changes,
        open.opened.agreed_topic_version,
        None,
    )
    .last()
    .map(|cause| cause.event_id())
    .or_else(|| open.opened.causes.last().map(|cause| cause.event_id))
    .unwrap_or(open.opened_event_id);
    let Some(since) = read
        .event_time(revision)
        .or_else(|| read.event_time(open.opened_event_id))
    else {
        return Ok(None);
    };
    let mut item = read.draft(
        tags::RECONSIDERATION_OPEN,
        AttentionCategory::DissentAndPremises,
        ideapot_domain::agreement::official_stream_id(read.topic_id),
        revision,
        since,
        [
            format!(
                "Official version {} is under reconsideration after a recorded change.",
                open.opened.official_version
            ),
            format!(
                "It was agreed at Topic v{}; the topic is now at Topic v{now}. It stays the official content until the decision is officialized again or every related member confirms that no change is needed.",
                open.opened.agreed_topic_version
            ),
            "Review the causes, then confirm that no change is needed or state your position on the decision again.".into(),
        ],
    );
    item.links = vec![
        link("Open decision and consensus", "decision".into()),
        impact_link(read, Some(revision)),
    ];
    Ok(Some(item))
}

/// Outstanding execution requests are actions for required judges only.
/// Closing a reconsideration does not dismiss the execution's request.
pub(super) fn execution_request_items(read: &TopicRead<'_>) -> Result<Vec<Draft>, AttentionError> {
    use ideapot_domain::execution::{self, JudgmentRequestEffect};

    let state = crate::services::execution::fold_executions(read.s0)?;
    if state.executions.is_empty() {
        return Ok(Vec::new());
    }
    let owner = crate::services::execution::topic_owner(read.s0)?;
    let judges = execution::required_judges(owner, &read.s0.access.facts);
    if !judges.judges.contains(&read.viewer) {
        return Ok(Vec::new());
    }
    let mut items = Vec::new();
    for record in &state.executions {
        if record.completed.is_some()
            || record.current_round_statements().contains_key(&read.viewer)
        {
            continue;
        }
        let Some((event_id, request)) = execution::open_request(record) else {
            continue;
        };
        let Some(since) = read.event_time(*event_id) else {
            continue;
        };
        let number = record.registered.number;
        let reconsideration = request.reconsideration;
        let official_version = request.official_version;
        let (reason, impact) = match request.effect {
            JudgmentRequestEffect::Halted => (
                format!("Execution {number} is halted pending a joint judgment after reconsideration {reconsideration} of official version {official_version} opened."),
                "It is treated as irreversible, so its progress and completion are refused until every required judge states the same judgment. Silence is not a judgment.",
            ),
            JudgmentRequestEffect::JudgmentNeeded => (
                format!("Execution {number} needs a joint judgment after reconsideration {reconsideration} of official version {official_version} opened."),
                "It is reversible and may continue, but it needs a judgment with its risk and conditions from every required judge. Silence is not a judgment.",
            ),
        };
        let mut item = read.draft(
            tags::EXECUTION_JUDGMENT_REQUESTED,
            AttentionCategory::ChangesAffectingMe,
            record.registered.execution_id,
            *event_id,
            since,
            [
                reason,
                impact.into(),
                format!("State your judgment on Execution {number}."),
            ],
        );
        item.links
            .push(link("Open execution", format!("execution-{number}")));
        let source = read
            .reconsiderations
            .reconsiderations
            .iter()
            .find(|record| record.opened.reconsideration == reconsideration)
            .and_then(|record| record.opened.causes.first())
            .map(|cause| cause.event_id);
        if let Some(anchor) = impact_anchor(read, source) {
            item.links.push(impact_link_to(anchor));
        }
        items.push(item);
    }
    Ok(items)
}

/// Participation objections use only the already-authorized topic snapshot:
/// current parties determine next steps, while only a recorded resolution
/// determines the result. Member removal can never manufacture a result.
pub(super) fn scope_objection_items(read: &TopicRead<'_>) -> Result<Vec<Draft>, AttentionError> {
    use ideapot_domain::topic::scope_objection::{
        objection_status, required_parties, ObjectionStatus, ScopeOutcome, ScopePending,
    };

    let state = crate::services::scope_objection::fold_scope_objections(read.s0)?;
    if state.objections.is_empty() {
        return Ok(Vec::new());
    }
    let owner = crate::services::execution::topic_owner(read.s0)?;
    let facts = &read.s0.access.facts;
    let latest_own = state
        .objections
        .iter()
        .rev()
        .find(|record| record.raised.objector == read.viewer)
        .map(|record| record.raised.objection);
    let mut items = Vec::new();
    for record in &state.objections {
        let number = record.raised.objection;
        let parties = required_parties(owner, record.raised.objector, facts);
        let status = objection_status(record, &parties, facts);
        let viewer_has_judged = record
            .judgments
            .iter()
            .any(|(_, judgment)| judgment.party == read.viewer);
        let scope_link = || AttentionLinkWire {
            label: "Open the participation objection".into(),
            anchor: format!("impact-scope-objection-{number}"),
            screen: AttentionScreenWire::Impact,
        };
        let open = matches!(
            status,
            ObjectionStatus::Reviewing | ObjectionStatus::Unresolved(_)
        );
        if open
            && parties.parties.contains(&read.viewer)
            && (!viewer_has_judged || status == ObjectionStatus::Unresolved(ScopePending::Differ))
        {
            let objector = crate::services::member_name(read.s0, record.raised.objector);
            if !viewer_has_judged {
                let since = read
                    .event_time(record.raised_event_id)
                    .ok_or(AttentionError::Storage)?;
                let mut item = read.draft(
                    tags::SCOPE_OBJECTION_JUDGMENT,
                    AttentionCategory::DissentAndPremises,
                    record.raised.objection_id,
                    record.raised_event_id,
                    since,
                    [
                        format!("{objector} objects to being left out of the related members (participation objection {number})."),
                        format!("The participation scope stays unchanged until the topic owner, {objector} and every related member state the same judgment."),
                        "Read the objection, then accept or reject it with a reason.".into(),
                    ],
                );
                item.links.push(scope_link());
                items.push(item);
            } else {
                let revision = record
                    .judgments
                    .last()
                    .map(|(event_id, _)| *event_id)
                    .ok_or(AttentionError::Storage)?;
                let since = read.event_time(revision).ok_or(AttentionError::Storage)?;
                let mut item = read.draft(
                    tags::SCOPE_OBJECTION_UNRESOLVED,
                    AttentionCategory::DissentAndPremises,
                    record.raised.objection_id,
                    revision,
                    since,
                    [
                        format!("Participation objection {number} by {objector} is unresolved: the required parties stated different judgments."),
                        "The participation scope stays unchanged. Silence or a single judgment does not decide it.".into(),
                        "Read the other judgments; state your judgment again if your view changed.".into(),
                    ],
                );
                item.links.push(scope_link());
                items.push(item);
            }
        }
        if record.raised.objector != read.viewer || latest_own != Some(number) {
            continue;
        }
        let Some((revision, resolution)) = &record.resolution else {
            continue;
        };
        let result_version = match resolution.outcome {
            ScopeOutcome::Accepted => resolution
                .topic_version
                .checked_add(2)
                .ok_or(AttentionError::Storage)?,
            ScopeOutcome::Rejected => resolution.topic_version,
        };
        if facts.version != result_version {
            continue;
        }
        let since = read.event_time(*revision).ok_or(AttentionError::Storage)?;
        let (reason, impact, action) = match resolution.outcome {
            ScopeOutcome::Accepted => (
                format!("Your participation objection {number} was accepted."),
                format!("You are a related member from Topic v{result_version}. The decision now needs your agreement, and earlier statements no longer count."),
                "Check your understanding and state your position on the decision.",
            ),
            ScopeOutcome::Rejected => (
                format!("Your participation objection {number} was rejected."),
                "Every required party rejected it; the participation scope is unchanged.".into(),
                "Read the judgments and their reasons.",
            ),
        };
        let mut item = read.draft(
            tags::SCOPE_OBJECTION_RESULT,
            AttentionCategory::ChangesAffectingMe,
            record.raised.objection_id,
            *revision,
            since,
            [reason, impact, action.into()],
        );
        item.links.push(scope_link());
        if resolution.outcome == ScopeOutcome::Accepted {
            item.links
                .push(link("Open decision and consensus", "decision".into()));
        }
        items.push(item);
    }
    Ok(items)
}

// ── Client relay (S-11) ──────────────────────────────────────────────────────

/// A link to an element of the topic's client relay (S-11).
fn client_relay_link(label: &str, anchor: String) -> AttentionLinkWire {
    AttentionLinkWire {
        label: label.into(),
        anchor,
        screen: AttentionScreenWire::ClientRelay,
    }
}

/// Whether the viewer, at Topic v`since` or later, checked their
/// understanding, stated a position on the decision or confirmed that an
/// open reconsideration needs no change: the step a context change asks of
/// a related member. Topic versions only; never a clock.
fn acted_since(read: &TopicRead<'_>, since: u64) -> bool {
    use ideapot_domain::agreement::reconsideration::ReconsiderationEvent;

    read.s0.events.iter().any(|record| match &record.event {
        DomainEvent::AlignmentRecorded(event) => {
            event.member == read.viewer
                && event.topic_id == read.topic_id
                && event.topic_version >= since
        }
        DomainEvent::DecisionStatementRecorded(event) => {
            event.member == read.viewer
                && event.topic_id == read.topic_id
                && event.topic_version >= since
        }
        DomainEvent::Reconsideration(ReconsiderationEvent::NoChangeConfirmed(event)) => {
            event.member == read.viewer
                && event.topic_id == read.topic_id
                && event.topic_version >= since
        }
        _ => false,
    })
}

/// Items from the client relay records of `s0`, folded once by the caller:
/// a client statement that changed the existing context (K1) and the client
/// review of the current official version (K2) for current related members,
/// and the client's answer to the viewer's own question (K3). Every item
/// comes from a recorded statement or response; a kept, relayed or
/// unanswered question, a recorded no response, a result relay without a
/// response and time passing never make one. No clock is an input.
///
/// The relay causes read here are `ClientStatementRecorded` (K1) and
/// `ClientReviewRecorded` (K2's topic version); a new relay cause kind needs
/// its own arm in both.
pub(super) fn client_relay_items(
    read: &TopicRead<'_>,
    state: &ClientRelayState,
    official: Option<&CurrentOfficial>,
) -> Vec<Draft> {
    let facts = &read.s0.access.facts;
    if !facts.members.contains(&read.viewer) {
        return Vec::new();
    }
    let related = facts.related.contains(&read.viewer);
    let causes = if related {
        context_reason::causes_since(read.viewer, read.s0, read.premise_changes, 0, None)
    } else {
        Vec::new()
    };
    let mut items = Vec::new();
    if related {
        items.extend(changed_context_items(read, state, &causes));
        items.extend(official.and_then(|official| review_item(read, state, official, &causes)));
    }
    items.extend(answer_items(read, state));
    items
}

/// K1: per statement, its latest verified cause (recording, superseding
/// recording or correction), for a related member who did not make it and
/// has not acted at or after its topic version.
fn changed_context_items(
    read: &TopicRead<'_>,
    state: &ClientRelayState,
    causes: &[context_reason::ContextCause],
) -> Vec<Draft> {
    let mut latest: BTreeMap<Uuid, &context_reason::ContextCause> = BTreeMap::new();
    for cause in causes {
        if !cause.valid() || cause.cause().kind != crate::ChangeCauseKind::ClientStatementRecorded {
            continue;
        }
        let crate::ChangeTarget::ClientStatement { id } = cause.cause().target else {
            continue;
        };
        // Causes are in ledger order: a later one replaces an earlier one.
        latest.insert(id, cause);
    }
    let current = read.s0.access.facts.version;
    let mut items = Vec::new();
    for (statement_id, cause) in latest {
        let Some(statement) = state.statement_by_id(statement_id) else {
            continue;
        };
        if statement.superseded_by.is_some() {
            continue;
        }
        let Some(source) =
            context_reason::client_statement_source(read.viewer, read.s0, cause.cause())
        else {
            continue;
        };
        let (number, actor) = match &source {
            context_reason::ClientStatementSource::Recorded { recorded, .. }
            | context_reason::ClientStatementSource::Superseding { recorded, .. } => {
                (recorded.statement, recorded.recorder)
            }
            context_reason::ClientStatementSource::Corrected { corrected, .. } => {
                (corrected.statement, corrected.corrected_by)
            }
        };
        let t = cause.topic_version;
        if actor == read.viewer || acted_since(read, t) {
            continue;
        }
        let record = source.record();
        let mut item = read.draft(
            tags::CLIENT_STATEMENT_CHANGED_CONTEXT,
            AttentionCategory::ChangesAffectingMe,
            statement_id,
            record.header.event_id,
            record.header.recorded_at,
            [
                context_reason::client_statement_sentence(read.s0, &source, t),
                format!("You are a related member. Understanding checks and decision statements from before Topic v{t} are no longer current."),
                format!("Read what the client said, then check your understanding or state your position again at Topic v{current}."),
            ],
        );
        item.links = vec![
            client_relay_link(
                "Open the client statement",
                format!("client-statement-{number}"),
            ),
            impact_link(read, Some(record.header.event_id)),
        ];
        items.push(item);
    }
    items
}

/// K2: the response that decides the client review of the current official
/// version, for a related member who did not record it. A response marked as
/// changing the context also ends once the member acted at or after its
/// topic version. Responses to earlier official versions make no item.
fn review_item(
    read: &TopicRead<'_>,
    state: &ClientRelayState,
    official: &CurrentOfficial,
    causes: &[context_reason::ContextCause],
) -> Option<Draft> {
    let official_version = official.record.official_version;
    let review = state.version_review(official_version)?;
    let recorded = &review.recorded;
    if recorded.recorder == read.viewer {
        return None;
    }
    let marked = match recorded.changes {
        Some(_) => Some(
            causes
                .iter()
                .find(|cause| {
                    cause.event_id() == review.event_id
                        && cause.cause().kind
                            == ideapot_domain::cause::ChangeCauseKind::ClientReviewRecorded
                        && cause.valid()
                })?
                .topic_version,
        ),
        None => None,
    };
    if marked.is_some_and(|t| acted_since(read, t)) {
        return None;
    }
    let since = read.event_time(review.event_id)?;
    let recorder = crate::services::member_name(read.s0, recorded.recorder);
    let (n, k, v) = (recorded.review, recorded.result_relay, official_version);
    let (what, qualifier) = match &recorded.outcome {
        ClientReviewOutcome::Accepted => ("accepted", ""),
        ClientReviewOutcome::ConditionallyAccepted { .. } => ("accepted", " with conditions"),
        ClientReviewOutcome::NotAccepted => ("did not accept", ""),
        ClientReviewOutcome::ChangeRequested => ("requested changes to", ""),
    };
    let impact = match (&recorded.outcome, marked) {
        (ClientReviewOutcome::Accepted, _) => format!("The client's acceptance is recorded only for official version {v}. It does not change the team's agreement or the official content."),
        (ClientReviewOutcome::ConditionallyAccepted { .. }, _) => {
            format!("The client's acceptance is recorded only for official version {v}. It does not change the team's agreement or the official content. The client's conditions are in the client relay.")
        }
        (_, Some(t)) => format!("It changed the existing context at Topic v{t}. Understanding checks and decision statements from before it are no longer current."),
        (_, None) => "It is not marked as changing the existing context, so the topic, its agreement and its official content are unchanged.".into(),
    };
    let action = match marked {
        Some(_) => format!(
            "Read the client's response, then check your understanding or state your position again at Topic v{}.",
            read.s0.access.facts.version
        ),
        None => "Read the client's response.".into(),
    };
    let mut item = read.draft(
        tags::CLIENT_REVIEW_RECORDED,
        AttentionCategory::ChangesAffectingMe,
        recorded.review_id,
        review.event_id,
        since,
        [
            format!("{recorder} recorded that the client {what} official version {v}{qualifier} (client review response {n} to relay {k})."),
            impact,
            action,
        ],
    );
    item.links = vec![client_relay_link(
        "Open the client response",
        format!("client-review-{n}"),
    )];
    if marked.is_some() {
        item.links.push(impact_link(read, Some(review.event_id)));
    }
    Some(item)
}

/// K3: per question the viewer kept, the client's answer with the highest
/// number that nothing superseded, keyed by its latest fact (the recording
/// or its last correction), unless the viewer made that fact. It stays while
/// the answer does; reading it only marks it read.
fn answer_items(read: &TopicRead<'_>, state: &ClientRelayState) -> Vec<Draft> {
    let mut items = Vec::new();
    for question in &state.questions {
        let posed = &question.posed;
        if posed.author != read.viewer {
            continue;
        }
        let Some(answer) = state
            .answers_to(posed.question)
            .filter(|answer| answer.superseded_by.is_none())
            .max_by_key(|answer| answer.recorded.statement)
        else {
            continue;
        };
        let q = posed.question;
        let s = answer.recorded.statement;
        let (event_id, actor, reason) = match answer.corrections.last() {
            Some(correction) => (
                correction.event_id,
                correction.corrected.corrected_by,
                format!(
                    "{} corrected the record of the client's answer to your question {q} (client statement {s}, wording v{}).",
                    crate::services::member_name(read.s0, correction.corrected.corrected_by),
                    correction.corrected.version
                ),
            ),
            None => {
                let recorder = crate::services::member_name(read.s0, answer.recorded.recorder);
                let reason = match answer.recorded.supersedes {
                    Some(p) => format!("{recorder} recorded what the client said later in answer to your question {q} as client statement {s}; it supersedes client statement {p}."),
                    None => format!("{recorder} recorded the client's answer to your question {q} as client statement {s}."),
                };
                (answer.event_id, answer.recorded.recorder, reason)
            }
        };
        if actor == read.viewer {
            continue;
        }
        let Some(since) = read.event_time(event_id) else {
            continue;
        };
        let mut item = read.draft(
            tags::CLIENT_ANSWER_TO_YOUR_QUESTION,
            AttentionCategory::ChangesAffectingMe,
            question.event_id,
            event_id,
            since,
            [
                reason,
                "It is the client's answer in their own words, recorded by the team; it is not a team interpretation or the team's agreement.".into(),
                "Read the client's answer.".into(),
            ],
        );
        item.links = vec![client_relay_link(
            "Open the client's answer",
            format!("client-statement-{s}"),
        )];
        items.push(item);
    }
    items
}

/// D4: a conclusion depends on a conditional premise that a later review
/// changed, and the conclusion was not reviewed since.
pub(super) async fn premise_items(
    read: &TopicRead<'_>,
    content: &dyn ContentStorePort,
) -> Result<Vec<Draft>, AttentionError> {
    use ideapot_domain::claim::ClaimRecorded;
    struct Review {
        index: usize,
        event_id: Uuid,
        at: i64,
        previous: EpistemicState,
        previous_condition: Option<crate::ContentRef>,
        state: EpistemicState,
        condition: Option<crate::ContentRef>,
    }
    struct Relation {
        index: usize,
        conclusion: Uuid,
        premise: Uuid,
        premise_conditional: bool,
    }
    let is_conditional = |state: EpistemicState| {
        matches!(
            state,
            EpistemicState::ConditionalAssumption | EpistemicState::IfPremise
        )
    };
    let mut current: BTreeMap<Uuid, (EpistemicState, Option<crate::ContentRef>)> = BTreeMap::new();
    let mut reviews: BTreeMap<Uuid, Vec<Review>> = BTreeMap::new();
    let mut relations = Vec::new();
    for (index, record) in read.s0.events.iter().enumerate() {
        match &record.event {
            DomainEvent::ClaimRecorded(ClaimRecorded {
                claim_id,
                state,
                condition,
                ..
            }) => {
                current.insert(*claim_id, (*state, condition.clone()));
            }
            DomainEvent::ClaimReviewed(event) => {
                // A review that states no condition keeps the earlier one.
                let condition = event.condition.clone().or_else(|| {
                    current
                        .get(&event.claim_id)
                        .and_then(|(_, condition)| condition.clone())
                });
                if let Some((previous, previous_condition)) =
                    current.insert(event.claim_id, (event.state, condition.clone()))
                {
                    reviews.entry(event.claim_id).or_default().push(Review {
                        index,
                        event_id: record.header.event_id,
                        at: record.header.recorded_at,
                        previous,
                        previous_condition,
                        state: event.state,
                        condition,
                    });
                }
            }
            DomainEvent::ClaimRelated(event) if event.kind == RelationKind::DependsOn => {
                relations.push(Relation {
                    index,
                    conclusion: event.claim_id,
                    premise: event.related_claim_id,
                    premise_conditional: current
                        .get(&event.related_claim_id)
                        .is_some_and(|(state, _)| is_conditional(*state)),
                });
            }
            _ => {}
        }
    }
    let claim = |id: Uuid| {
        read.workbench
            .claims
            .iter()
            .find(|claim| claim.claim_id == id)
    };
    let mut items: Vec<Draft> = Vec::new();
    for relation in &relations {
        let (Some(conclusion), Some(premise)) =
            (claim(relation.conclusion), claim(relation.premise))
        else {
            continue;
        };
        if !read.workbench.relations.iter().any(|shown| {
            shown.kind == "Depends on"
                && shown.claim_id == relation.conclusion
                && shown.related_claim_id == relation.premise
        }) {
            continue;
        }
        if !(relation.premise_conditional || conditional(&premise.state)) {
            continue;
        }
        let mut changing = None;
        for review in reviews
            .get(&relation.premise)
            .map(Vec::as_slice)
            .unwrap_or_default()
            .iter()
            .filter(|review| review.index > relation.index)
        {
            let changed = review.previous != review.state
                || condition_text(content, review.previous_condition.as_ref()).await?
                    != condition_text(content, review.condition.as_ref()).await?;
            if changed {
                changing = Some(review);
            }
        }
        let Some(review) = changing else {
            continue;
        };
        let concluded_since = reviews
            .get(&relation.conclusion)
            .is_some_and(|later| later.iter().any(|entry| entry.index > review.index));
        if concluded_since {
            continue;
        }
        let previous_state = state_label(review.previous);
        let mut item = read.draft(
            tags::PREMISE_CHANGED,
            AttentionCategory::DissentAndPremises,
            conclusion.claim_id,
            review.event_id,
            review.at,
            [
                "A premise of a conclusion changed.".into(),
                "A conclusion depends on this premise.".into(),
                "Review the conclusion.".into(),
            ],
        );
        item.premise = Some(AttentionPremiseWire {
            state: premise.state.clone(),
            previous_state: (previous_state != premise.state).then(|| previous_state.into()),
            condition: premise.condition.clone(),
        });
        item.links = vec![
            link(
                "Open the conclusion",
                format!("claim-{}", conclusion.claim_id),
            ),
            link("Open the premise", format!("claim-{}", premise.claim_id)),
        ];
        if !items.iter().any(|existing| existing.key == item.key) {
            items.push(item);
        }
    }
    Ok(items)
}

async fn condition_text(
    content: &dyn ContentStorePort,
    reference: Option<&crate::ContentRef>,
) -> Result<Option<String>, AttentionError> {
    match reference {
        Some(reference) => content
            .get(reference)
            .await?
            .map(Some)
            .ok_or(AttentionError::Storage),
        None => Ok(None),
    }
}
