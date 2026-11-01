// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The viewer's own attention list and personal notification settings.
//!
//! Items are computed on every read from facts the viewer may already read
//! (expert requests and answers, understanding checks, the workbench and the
//! decision), never stored. Each item exists only while the viewer's next step
//! is available. Importance, read state and delivery settings only order and
//! word the list: they are never an input to access, understanding, stance,
//! agreement, realtime delivery or AI context. Personal settings and read marks
//! live on the viewer's own stream and are written by no one else.

use parking_lot::Mutex;
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::Arc,
};

use ideapot_domain::{
    claim::{EpistemicState, ObjectionStatus, RelationKind},
    expert_exchange::ExpertExchangeStatus,
    notification::{
        decide_mark_read, decide_set_delivery, effective_delivery, importance,
        notification_preferences_stream_id, AttentionCategory, AttentionItemKey, Importance,
        NotificationDelivery, NotificationPreferences,
    },
};
use ideapot_kernel::{
    sha2::{Digest, Sha256},
    LedgerPosition,
};
use ideapot_wire::{
    AttentionCategoryWire, AttentionImportanceWire, AttentionItemWire, AttentionLinkWire,
    AttentionListWire, AttentionPremiseWire, AttentionSummaryWire, ClaimReviewNeedWire, ClaimWire,
    ConsensusWire, NotificationDeliveryWire, NotificationSettingsWire, TopicAgreementWire,
    TopicUnderstandingWire, TopicWorkbenchWire,
};

use super::{
    access::AccessService,
    agreement::TopicAgreementService,
    ai_session::AiSessionCommandError,
    context_reason,
    expert_request_delivery::ExpertRequestDelivery,
    understanding::TopicUnderstandingService,
    workbench::{
        allowed_materials, handle, objection_models, state_label, Fold, TopicWorkbenchService,
        WorkbenchError,
    },
};
use crate::{
    AccessReadPort, ActorKind, ClockPort, CommitBatch, CommitPort, ContentStorePort, DomainEvent,
    EventHeader, ExpectedStreamVersion, IdPort, IdempotencyKey, IdempotencyRecord,
    LedgerReaderPort, PortError, Principal, RecordedDomainEvent, TopicListPort, Uuid,
    WorkbenchReadPort, WorkbenchSnapshot,
};
use ideapot_domain::notification::NotificationEvent;

const SCHEMA_VERSION: u32 = 1;
const DAY_MICROS: i64 = 86_400_000_000;
/// One read plus up to three re-reads of a topic that changes while it is
/// read; then the whole read fails: a list that silently lacks one topic could
/// hide important dissent.
const TOPIC_READ_ATTEMPTS: usize = 4;

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AttentionError {
    Unauthenticated,
    NotFound,
    Denied,
    Conflict,
    Storage,
    Invalid(String),
}

impl AttentionError {
    /// The message a server function sends to the browser.
    pub fn wire_message(&self) -> String {
        match self {
            Self::Unauthenticated => "unauthenticated".into(),
            Self::NotFound => "not found".into(),
            Self::Denied => "denied".into(),
            Self::Conflict => "conflict".into(),
            Self::Storage => "unavailable".into(),
            Self::Invalid(message) => message.clone(),
        }
    }
}

impl core::fmt::Display for AttentionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&self.wire_message())
    }
}
impl std::error::Error for AttentionError {}

impl From<PortError> for AttentionError {
    fn from(error: PortError) -> Self {
        match error {
            PortError::Conflict => Self::Conflict,
            PortError::NotFound => Self::NotFound,
            PortError::Denied => Self::Denied,
            PortError::Unavailable(_) => Self::Storage,
        }
    }
}

impl From<WorkbenchError> for AttentionError {
    fn from(error: WorkbenchError) -> Self {
        match error {
            WorkbenchError::NotFound => Self::NotFound,
            WorkbenchError::Conflict => Self::Conflict,
            WorkbenchError::Unavailable | WorkbenchError::Invalid(_) => Self::Storage,
        }
    }
}

impl From<AiSessionCommandError> for AttentionError {
    fn from(error: AiSessionCommandError) -> Self {
        match error {
            AiSessionCommandError::NotFound => Self::NotFound,
            AiSessionCommandError::Conflict => Self::Conflict,
            AiSessionCommandError::Unauthenticated => Self::Unauthenticated,
            AiSessionCommandError::Denied => Self::Denied,
            _ => Self::Storage,
        }
    }
}

/// Everything a list read needs. `sessions` is absent when expert requests are
/// not configured; that category is then empty.
#[derive(Clone)]
pub struct AttentionReadPorts<'a> {
    pub topic_list: Arc<dyn TopicListPort>,
    pub access: Arc<dyn AccessReadPort>,
    pub workbench: Arc<dyn WorkbenchReadPort>,
    pub sessions: Option<Arc<dyn crate::AiSessionReadPort>>,
    pub content: Arc<dyn ContentStorePort>,
    pub ledger: &'a dyn LedgerReaderPort,
    pub clock: Arc<dyn ClockPort>,
}

/// Dependencies of one atomic personal command (same shape as the sharing
/// policy commands).
#[derive(Clone, Copy)]
pub struct AttentionCommandPorts<'a> {
    pub commit: &'a dyn CommitPort,
    pub ledger: &'a dyn LedgerReaderPort,
    pub ids: &'a dyn IdPort,
    pub clock: &'a dyn ClockPort,
}

pub struct AttentionService<'a> {
    pub ports: AttentionReadPorts<'a>,
}

fn human_id(principal: &Principal) -> Result<Uuid, AttentionError> {
    if principal.actor.kind != ActorKind::Human {
        return Err(AttentionError::Denied);
    }
    principal
        .actor
        .id
        .parse()
        .map_err(|_| AttentionError::Unauthenticated)
}

// ── Item vocabulary ──────────────────────────────────────────────────────────

/// One computed item before settings and ordering are applied.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Draft {
    key: AttentionItemKey,
    category: AttentionCategory,
    topic_id: Uuid,
    topic_title: String,
    reason: String,
    impact: String,
    action: String,
    premise: Option<AttentionPremiseWire>,
    conditions: Option<String>,
    links: Vec<AttentionLinkWire>,
    since_micros: i64,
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
struct TopicRead<'a> {
    viewer: Uuid,
    topic_id: Uuid,
    title: String,
    /// The topic as first read; all lookups of event ids use this one.
    s0: &'a WorkbenchSnapshot,
    /// The topic as last read; the final authorization.
    s2: &'a crate::TopicAccessSnapshot,
    workbench: &'a TopicWorkbenchWire,
    understanding: &'a TopicUnderstandingWire,
    agreement: &'a TopicAgreementWire,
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

struct ExpertInputs {
    incoming: Vec<crate::IncomingExpertRequest>,
    sent: Vec<crate::SentExpertRequest>,
}

fn expert_items(read: &TopicRead<'_>, inputs: &ExpertInputs) -> Vec<Draft> {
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
            "incoming_request",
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
                    "expert_answer_received",
                    [
                        format!("{expert} answered your request."),
                        "An expert answer is available to you. It is not your understanding check."
                            .to_string(),
                        "Read the answer.".to_string(),
                    ],
                )
            } else {
                (
                    "expert_decline_received",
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
                "unsent_request",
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

fn understanding_item(read: &TopicRead<'_>) -> Option<Draft> {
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
        "understanding_outdated",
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
    item.links = vec![link(
        "Open understanding and stance",
        "understanding".into(),
    )];
    Some(item)
}

fn claim_review_items(read: &TopicRead<'_>, fold: &Fold, allowed: &BTreeSet<Uuid>) -> Vec<Draft> {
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
        let cited: BTreeSet<Uuid> = refs
            .current
            .evidence
            .iter()
            .map(|citation| citation.material_id)
            .filter(|id| allowed.contains(id))
            .collect();
        let change = read.s0.events.iter().rev().find_map(|record| {
            let material = match &record.event {
                DomainEvent::MaterialRevised(event) => event.material_id,
                DomainEvent::MaterialWithdrawn(event) => event.material_id,
                DomainEvent::MaterialAccessLost(event) => event.material_id,
                _ => return None,
            };
            cited
                .contains(&material)
                .then_some((record.header.event_id, record.header.recorded_at))
        });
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
        };
        let mut item = read.draft(
            "claim_review_needed",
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
        items.push(item);
    }
    items
}

fn objection_items(read: &TopicRead<'_>, fold: &Fold, allowed: &BTreeSet<Uuid>) -> Vec<Draft> {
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
                        "objection_on_your_claim",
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
                        "unresolved_objection",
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
fn statement_item(read: &TopicRead<'_>) -> Option<Draft> {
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
        "statement_not_current",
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
    item.links = vec![link("Open decision and consensus", "decision".into())];
    Some(item)
}

// ── Category 3: dissent and conditional premises ─────────────────────────────

fn dispute_items(read: &TopicRead<'_>, fold: &Fold) -> Vec<Draft> {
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
        let Some((event_id, at)) =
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
                        Some((record.header.event_id, record.header.recorded_at))
                    }
                    _ => None,
                })
        else {
            continue;
        };
        let contributor = fold
            .claims
            .get(&relation.claim_id)
            .map(|refs| member_name(read.s0, refs.current.contributor, "a member"))
            .unwrap_or_else(|| "a member".into());
        let mut item = read.draft(
            "claim_dispute",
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

fn dissent_items(read: &TopicRead<'_>) -> Vec<Draft> {
    let Some(decision) = read.agreement.decision.as_ref() else {
        return Vec::new();
    };
    let mut items = Vec::new();
    for member in &read.agreement.related_members {
        let Some(statement) = member.statement.as_ref() else {
            continue;
        };
        if member.is_viewer
            || statement.position != "Dissent"
            || statement.wording_version != decision.wording_version
        {
            continue;
        }
        let Some(member_id) = read
            .s0
            .access
            .facts
            .related
            .iter()
            .copied()
            .find(|id| handle(read.s0, *id) == member.handle)
        else {
            continue;
        };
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
            "decision_dissent",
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
fn conditions_item(read: &TopicRead<'_>) -> Option<Draft> {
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
        "decision_conditions_changed",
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

/// D4: a conclusion depends on a conditional premise that a later review
/// changed, and the conclusion was not reviewed since.
async fn premise_items(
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
            "premise_changed",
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

// ── Summaries ────────────────────────────────────────────────────────────────

/// `YYYY-MM-DD` of the UTC day `days` after 1970-01-01.
fn civil_date(days: i64) -> String {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}-{month:02}-{day:02}")
}

fn category_wire(category: AttentionCategory) -> AttentionCategoryWire {
    match category {
        AttentionCategory::ExpertRequests => AttentionCategoryWire::ExpertRequests,
        AttentionCategory::ChangesAffectingMe => AttentionCategoryWire::ChangesAffectingMe,
        AttentionCategory::DissentAndPremises => AttentionCategoryWire::DissentAndPremises,
    }
}

fn delivery_wire(delivery: NotificationDelivery) -> NotificationDeliveryWire {
    match delivery {
        NotificationDelivery::Immediate => NotificationDeliveryWire::Immediate,
        NotificationDelivery::DailySummary => NotificationDeliveryWire::DailySummary,
    }
}

fn delivery_domain(delivery: NotificationDeliveryWire) -> NotificationDelivery {
    match delivery {
        NotificationDeliveryWire::Immediate => NotificationDelivery::Immediate,
        NotificationDeliveryWire::DailySummary => NotificationDelivery::DailySummary,
    }
}

fn settings_wire(preferences: &NotificationPreferences) -> NotificationSettingsWire {
    NotificationSettingsWire {
        expert_requests: delivery_wire(preferences.expert_requests),
        changes_affecting_me: delivery_wire(preferences.changes_affecting_me),
    }
}

/// One line per batched category for the previous UTC day. The same day has
/// none: the items are already in the list.
fn summaries(
    preferences: &NotificationPreferences,
    items: &[Draft],
    now_micros: i64,
) -> Vec<AttentionSummaryWire> {
    let today = now_micros.div_euclid(DAY_MICROS) * DAY_MICROS;
    let yesterday = today - DAY_MICROS;
    let day = civil_date(yesterday.div_euclid(DAY_MICROS));
    [
        AttentionCategory::ExpertRequests,
        AttentionCategory::ChangesAffectingMe,
    ]
    .into_iter()
    .filter(|category| {
        effective_delivery(preferences, *category) == NotificationDelivery::DailySummary
    })
    .filter_map(|category| {
        let count = items
            .iter()
            .filter(|item| {
                item.category == category
                    && item.since_micros >= yesterday
                    && item.since_micros < today
            })
            .count();
        u32::try_from(count)
            .ok()
            .filter(|count| *count > 0)
            .map(|count| AttentionSummaryWire {
                category: category_wire(category),
                day: day.clone(),
                count,
            })
    })
    .collect()
}

// ── Personal stream ──────────────────────────────────────────────────────────

async fn load_preferences(
    ledger: &dyn LedgerReaderPort,
    person: Uuid,
) -> Result<(NotificationPreferences, u64), AttentionError> {
    let stream_id = notification_preferences_stream_id(person);
    let events = ledger.load_events(stream_id).await?;
    let version = u64::try_from(events.len()).map_err(|_| AttentionError::Storage)?;
    let mut preferences = NotificationPreferences::default();
    for recorded in &events {
        match &recorded.event {
            DomainEvent::Notification(event) => preferences
                .evolve(person, event)
                .map_err(|_| AttentionError::Storage)?,
            _ => return Err(AttentionError::Storage),
        }
    }
    Ok((preferences, version))
}

/// The viewer's own settings; defaults when nothing was ever saved.
pub async fn read_notification_settings(
    ledger: &dyn LedgerReaderPort,
    principal: &Principal,
) -> Result<NotificationSettingsWire, AttentionError> {
    let person = human_id(principal)?;
    let (preferences, _) = load_preferences(ledger, person).await?;
    Ok(settings_wire(&preferences))
}

fn command_key(person: Uuid, command_type: &str, command_id: Uuid) -> IdempotencyKey {
    IdempotencyKey {
        principal_id: person,
        command_type: command_type.into(),
        scope_marker: "personal-notification-preferences".into(),
        key: command_id,
    }
}

fn record(
    ports: AttentionCommandPorts<'_>,
    principal: &Principal,
    stream_id: Uuid,
    command_id: Uuid,
    event: NotificationEvent,
) -> RecordedDomainEvent {
    let event = DomainEvent::Notification(event);
    RecordedDomainEvent {
        header: EventHeader {
            schema_version: 1,
            event_id: ports.ids.next_event_id(),
            causation_id: command_id,
            correlation_id: command_id,
            actor: principal.actor.clone(),
            recorded_at: ports.clock.now_micros(),
            stream_id,
            payload: crate::canonicalize(&event),
        },
        event,
    }
}

fn delivery_tag(delivery: NotificationDeliveryWire) -> u8 {
    match delivery {
        NotificationDeliveryWire::Immediate => 0,
        NotificationDeliveryWire::DailySummary => 1,
    }
}

/// Saves the viewer's own delivery choices. They apply to every topic and are
/// never a topic fact; an unchanged value records nothing.
pub async fn set_notification_settings(
    ports: AttentionCommandPorts<'_>,
    principal: &Principal,
    expert_requests: NotificationDeliveryWire,
    changes_affecting_me: NotificationDeliveryWire,
    command_id: Uuid,
) -> Result<NotificationSettingsWire, AttentionError> {
    let person = human_id(principal)?;
    let key = command_key(person, "SetNotificationSettings", command_id);
    let mut hasher = Sha256::new();
    hasher.update(b"notification-settings-v1");
    hasher.update([
        delivery_tag(expert_requests),
        delivery_tag(changes_affecting_me),
    ]);
    let digest: [u8; 32] = hasher.finalize().into();
    let _guard = ports.commit.acquire_command_guard(&key).await?;
    if ports
        .commit
        .lookup_idempotent(&key, digest)
        .await?
        .is_some()
    {
        return read_notification_settings(ports.ledger, principal).await;
    }
    let stream_id = notification_preferences_stream_id(person);
    let (preferences, version) = load_preferences(ports.ledger, person).await?;
    let event = decide_set_delivery(
        &preferences,
        person,
        delivery_domain(expert_requests),
        delivery_domain(changes_affecting_me),
    );
    ports
        .commit
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion { stream_id, version }],
            topic_guard: None,
            events: event
                .into_iter()
                .map(|event| record(ports, principal, stream_id, command_id, event))
                .collect(),
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: Vec::new(),
            },
        })
        .await?;
    read_notification_settings(ports.ledger, principal).await
}

/// Marks items of the viewer's current list as read. Reading never removes an
/// item. A key that is not in the list the viewer would get now (another
/// member's, unknown, or no longer present) is `NotFound`, all alike, and
/// nothing is written. The topics read only filter keys: their versions are not
/// declared, but the viewer's own stream version is.
pub async fn mark_attention_read(
    ports: AttentionCommandPorts<'_>,
    reads: AttentionReadPorts<'_>,
    principal: &Principal,
    scope: Option<Uuid>,
    keys: Vec<String>,
    command_id: Uuid,
) -> Result<(), AttentionError> {
    let person = human_id(principal)?;
    let invalid = || AttentionError::Invalid("Choose an item to mark as read".into());
    let mut requested = BTreeSet::new();
    for text in &keys {
        requested.insert(AttentionItemKey::parse_hex(text).ok_or_else(invalid)?);
    }
    if requested.is_empty() {
        return Err(invalid());
    }
    let key = command_key(person, "MarkAttentionRead", command_id);
    let mut hasher = Sha256::new();
    hasher.update(b"attention-read-v1");
    match scope {
        None => hasher.update([0u8]),
        Some(topic) => {
            hasher.update([1u8]);
            hasher.update(topic.as_bytes());
        }
    }
    for requested_key in &requested {
        hasher.update(requested_key.0);
    }
    let digest: [u8; 32] = hasher.finalize().into();
    let _guard = ports.commit.acquire_command_guard(&key).await?;
    if ports
        .commit
        .lookup_idempotent(&key, digest)
        .await?
        .is_some()
    {
        return Ok(());
    }
    let (list, _) = AttentionService { ports: reads }
        .read_reflected(principal, scope)
        .await?;
    let present: BTreeSet<&str> = list
        .items
        .iter()
        .map(|item| item.item_key.as_str())
        .collect();
    if !requested
        .iter()
        .all(|requested_key| present.contains(requested_key.to_hex().as_str()))
    {
        return Err(AttentionError::NotFound);
    }
    let stream_id = notification_preferences_stream_id(person);
    let (preferences, version) = load_preferences(ports.ledger, person).await?;
    let event = decide_mark_read(&preferences, person, &requested);
    ports
        .commit
        .commit(CommitBatch {
            expected_versions: vec![ExpectedStreamVersion { stream_id, version }],
            topic_guard: None,
            events: event
                .into_iter()
                .map(|event| record(ports, principal, stream_id, command_id, event))
                .collect(),
            content_writes: Vec::new(),
            attachment_writes: Vec::new(),
            reservation_judged_at_micros: None,
            idempotency: IdempotencyRecord {
                key,
                request_digest: digest,
                result_bytes: Vec::new(),
            },
        })
        .await?;
    Ok(())
}

// ── The list read ────────────────────────────────────────────────────────────

struct TopicResult {
    items: Vec<Draft>,
    position: LedgerPosition,
}

impl AttentionService<'_> {
    /// The viewer's list and the ledger position it reflects. With a `scope`,
    /// only that topic; a non-member and a missing topic are both `NotFound`.
    /// Without one, every topic the viewer may read. A topic that cannot be read
    /// consistently fails the read as a whole.
    pub async fn read_reflected(
        &self,
        viewer: &Principal,
        scope: Option<Uuid>,
    ) -> Result<(AttentionListWire, LedgerPosition), AttentionError> {
        let person = human_id(viewer)?;
        let ports = &self.ports;
        let mut position = None::<LedgerPosition>;
        let mut take = |next: LedgerPosition| {
            position = Some(position.map_or(next, |current| current.min(next)));
        };
        let mut drafts = Vec::new();
        let targets: Vec<(Uuid, Option<String>)> = match scope {
            Some(topic_id) => vec![(topic_id, None)],
            None => {
                let (listed, listed_position) = ports.topic_list.list_topics(person).await?;
                take(listed_position);
                listed
                    .into_iter()
                    .filter(|(_, snapshot)| {
                        AccessService::<dyn AccessReadPort>::topic_decision(person, snapshot)
                            .allowed
                    })
                    .map(|(item, _)| (item.topic_id, Some(item.title)))
                    .collect()
            }
        };
        for (topic_id, title) in targets {
            match self.read_topic(viewer, person, topic_id, title).await {
                Ok(result) => {
                    take(result.position);
                    drafts.extend(result.items);
                }
                // Lost access between listing and reading: that topic is gone
                // from the list, as it would be on the next read.
                Err(AttentionError::NotFound) if scope.is_none() => {}
                Err(error) => return Err(error),
            }
        }
        let (preferences, _) = load_preferences(ports.ledger, person).await?;
        let now = ports.clock.now_micros();
        drafts.sort_by(|a, b| {
            (
                std::cmp::Reverse(importance(a.category)),
                std::cmp::Reverse(a.since_micros),
                a.key,
            )
                .cmp(&(
                    std::cmp::Reverse(importance(b.category)),
                    std::cmp::Reverse(b.since_micros),
                    b.key,
                ))
        });
        drafts.dedup_by(|later, earlier| later.key == earlier.key);
        let summaries = summaries(&preferences, &drafts, now);
        let items = drafts
            .into_iter()
            .map(|draft| {
                let read = preferences.read.contains(&draft.key);
                let announce = !read
                    && effective_delivery(&preferences, draft.category)
                        == NotificationDelivery::Immediate;
                AttentionItemWire {
                    item_key: draft.key.to_hex(),
                    category: category_wire(draft.category),
                    importance: match importance(draft.category) {
                        Importance::High => AttentionImportanceWire::High,
                        Importance::Normal => AttentionImportanceWire::Normal,
                    },
                    topic_id: draft.topic_id,
                    topic_title: draft.topic_title,
                    reason: draft.reason,
                    impact: draft.impact,
                    action: draft.action,
                    premise: draft.premise,
                    conditions: draft.conditions,
                    links: draft.links,
                    since_micros: draft.since_micros,
                    read,
                    announce,
                }
            })
            .collect();
        let position = position.ok_or(AttentionError::Storage)?;
        Ok((
            AttentionListWire {
                schema_version: SCHEMA_VERSION,
                scope_topic_id: scope,
                read_at_micros: now,
                settings: settings_wire(&preferences),
                summaries,
                items,
            },
            position,
        ))
    }

    async fn read_topic(
        &self,
        viewer: &Principal,
        person: Uuid,
        topic_id: Uuid,
        title: Option<String>,
    ) -> Result<TopicResult, AttentionError> {
        for _ in 0..TOPIC_READ_ATTEMPTS {
            match self.read_topic_once(viewer, person, topic_id, &title).await {
                Err(AttentionError::Conflict) => continue,
                other => return other,
            }
        }
        Err(AttentionError::Conflict)
    }

    async fn member_snapshot(
        &self,
        person: Uuid,
        topic_id: Uuid,
    ) -> Result<WorkbenchSnapshot, AttentionError> {
        let snapshot = self
            .ports
            .workbench
            .workbench_snapshot(topic_id)
            .await?
            .ok_or(AttentionError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(person, &snapshot.access).allowed {
            return Err(AttentionError::NotFound);
        }
        Ok(snapshot)
    }

    async fn read_topic_once(
        &self,
        viewer: &Principal,
        person: Uuid,
        topic_id: Uuid,
        title: &Option<String>,
    ) -> Result<TopicResult, AttentionError> {
        let ports = &self.ports;
        // One full topic snapshot per attempt. Every viewer-scoped read below
        // is served from it, so they all describe the same facts and a read
        // of many topics costs one snapshot (and one ledger barrier) each.
        let s0 = self.member_snapshot(person, topic_id).await?;
        let pinned = Arc::new(Pinned {
            topic_id,
            snapshot: s0.clone(),
            workbench: ports.workbench.clone(),
            access: ports.access.clone(),
        });
        let services = || {
            (
                pinned.clone() as Arc<dyn WorkbenchReadPort>,
                pinned.clone() as Arc<dyn AccessReadPort>,
                ports.content.clone(),
                ports.clock.clone(),
            )
        };
        let now = ports.clock.now_micros();
        let version = s0.access.facts.version;
        let mut position = s0.access.authorization_position;
        // A view is read only when the snapshot holds a fact it could turn
        // into an item; an empty view yields no item of its own.
        let has_claims = s0
            .events
            .iter()
            .any(|record| matches!(record.event, DomainEvent::ClaimRecorded(_)));
        let workbench_view = if has_claims {
            let (workbench, access, content, clock) = services();
            let (view, read_position) =
                TopicWorkbenchService::new(workbench, access, content, clock)
                    .read_reflected(person, topic_id)
                    .await?;
            position = position.min(read_position);
            view
        } else {
            empty_workbench(topic_id, version, now)
        };
        let has_alignment = s0.events.iter().any(|record| {
            matches!(&record.event, DomainEvent::AlignmentRecorded(event) if event.member == person)
        });
        let understanding_view = if has_alignment {
            let (workbench, access, content, clock) = services();
            let (view, read_position) =
                TopicUnderstandingService::new(workbench, access, content, clock, None)
                    .read_reflected(person, topic_id)
                    .await?;
            position = position.min(read_position);
            view
        } else {
            TopicUnderstandingWire {
                schema_version: 1,
                topic_id,
                topic_version: version,
                read_at_micros: now,
                key_questions: Vec::new(),
                my_checks: Vec::new(),
                my_stances: Vec::new(),
                shared_stances: Vec::new(),
                my_key_questions: None,
            }
        };
        let has_decision = s0
            .events
            .iter()
            .any(|record| matches!(record.event, DomainEvent::DecisionProposed(_)));
        let agreement_view = if has_decision {
            let (workbench, access, content, clock) = services();
            let (view, read_position) =
                TopicAgreementService::new(workbench, access, content, clock)
                    .read_reflected(person, topic_id)
                    .await?;
            position = position.min(read_position);
            view
        } else {
            TopicAgreementWire {
                schema_version: 1,
                topic_id,
                topic_version: version,
                read_at_micros: now,
                viewer_related: s0.access.facts.related.contains(&person),
                decision: None,
                related_members: Vec::new(),
                consensus: ConsensusWire {
                    outcome: "NotConsensus".into(),
                    block_reason: Some("NoDecision".into()),
                    related: 0,
                    agree: 0,
                    dissent: 0,
                    hold: 0,
                    not_stated: 0,
                },
                history: Vec::new(),
                context_change: None,
            }
        };
        let mut expert = ExpertInputs {
            incoming: Vec::new(),
            sent: Vec::new(),
        };
        if let Some(sessions) = ports.sessions.as_ref() {
            // No session in the topic means no request to receive or send.
            let topic_sessions = sessions.session_facts_for_topic(topic_id).await?;
            if !topic_sessions.is_empty() {
                let pinned_sessions = PinnedSessions {
                    inner: sessions.clone(),
                    pinned: pinned.clone(),
                    exchanges: Mutex::new(BTreeMap::new()),
                };
                let delivery = ExpertRequestDelivery {
                    sessions: &pinned_sessions,
                    workbench: pinned.as_ref(),
                    content: ports.content.as_ref(),
                };
                let (incoming, incoming_position) =
                    delivery.incoming_reflected(viewer, topic_id).await?;
                position = position.min(incoming_position);
                expert.incoming = incoming;
                for (session_id, owner) in topic_sessions {
                    if owner != person {
                        continue;
                    }
                    let (sent, sent_position) = delivery.sent_reflected(viewer, session_id).await?;
                    position = position.min(sent_position);
                    expert.sent.extend(sent);
                }
            }
        }
        // Final authorization, read fresh: the viewer must still be a member
        // and the topic must not have changed since the snapshot. A removal in
        // between drops the whole topic; any other change is a retry, never a
        // partial list.
        let s2 = ports
            .access
            .topic_access_snapshot(topic_id)
            .await?
            .ok_or(AttentionError::NotFound)?;
        if !AccessService::<dyn AccessReadPort>::topic_decision(person, &s2).allowed {
            return Err(AttentionError::NotFound);
        }
        position = position.min(s2.authorization_position);
        if s2.facts.version != version {
            return Err(AttentionError::Conflict);
        }
        let topic_title = match title {
            Some(title) => title.clone(),
            None => {
                let opened = s0
                    .events
                    .iter()
                    .find_map(|record| match &record.event {
                        DomainEvent::TopicOpened(event) if event.topic_id == topic_id => {
                            Some(event.title.clone())
                        }
                        _ => None,
                    })
                    .ok_or(AttentionError::Storage)?;
                ports
                    .content
                    .get(&opened)
                    .await?
                    .ok_or(AttentionError::Storage)?
            }
        };
        let read = TopicRead {
            viewer: person,
            topic_id,
            title: topic_title,
            s0: &s0,
            s2: &s2,
            workbench: &workbench_view,
            understanding: &understanding_view,
            agreement: &agreement_view,
        };
        let fold = Fold::from_snapshot(&s0);
        let allowed = allowed_materials(person, &s0, &fold);
        let mut items = expert_items(&read, &expert);
        items.extend(understanding_item(&read));
        items.extend(claim_review_items(&read, &fold, &allowed));
        items.extend(objection_items(&read, &fold, &allowed));
        items.extend(statement_item(&read));
        items.extend(dispute_items(&read, &fold));
        items.extend(dissent_items(&read));
        items.extend(conditions_item(&read));
        items.extend(premise_items(&read, ports.content.as_ref()).await?);
        Ok(TopicResult { items, position })
    }
}

fn empty_workbench(topic_id: Uuid, topic_version: u64, now: i64) -> TopicWorkbenchWire {
    TopicWorkbenchWire {
        schema_version: 1,
        topic_id,
        title: String::new(),
        purpose: String::new(),
        purpose_version: 0,
        purpose_change: None,
        topic_version,
        read_at_micros: now,
        related_members: Vec::new(),
        invariants: Vec::new(),
        materials: Vec::new(),
        claims: Vec::new(),
        relations: Vec::new(),
        summary: Vec::new(),
        inaccessible_evidence_count: 0,
    }
}

/// The one snapshot of an attempt, served to every sub-read of that topic.
struct Pinned {
    topic_id: Uuid,
    snapshot: WorkbenchSnapshot,
    workbench: Arc<dyn WorkbenchReadPort>,
    access: Arc<dyn AccessReadPort>,
}

#[async_trait::async_trait]
impl WorkbenchReadPort for Pinned {
    async fn workbench_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<WorkbenchSnapshot>, PortError> {
        if topic_id == self.topic_id {
            Ok(Some(self.snapshot.clone()))
        } else {
            self.workbench.workbench_snapshot(topic_id).await
        }
    }
}

#[async_trait::async_trait]
impl AccessReadPort for Pinned {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::TopicAccessSnapshot>, PortError> {
        if topic_id == self.topic_id {
            Ok(Some(self.snapshot.access.clone()))
        } else {
            self.access.topic_access_snapshot(topic_id).await
        }
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<crate::TopicAccessSnapshot>, PortError> {
        self.access.topic_access_snapshots(principal).await
    }
}

/// Session reads for one attempt: topic facts come from the pinned snapshot
/// and each participant's exchanges are read once, however many of the
/// viewer's sessions ask.
struct PinnedSessions {
    inner: Arc<dyn crate::AiSessionReadPort>,
    pinned: Arc<Pinned>,
    exchanges: Mutex<BTreeMap<(Uuid, Uuid), crate::ParticipantExpertExchanges>>,
}

#[async_trait::async_trait]
impl AccessReadPort for PinnedSessions {
    async fn topic_access_snapshot(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::TopicAccessSnapshot>, PortError> {
        self.pinned.topic_access_snapshot(topic_id).await
    }

    async fn topic_access_snapshots(
        &self,
        principal: Uuid,
    ) -> Result<Vec<crate::TopicAccessSnapshot>, PortError> {
        self.pinned.topic_access_snapshots(principal).await
    }
}

#[async_trait::async_trait]
impl crate::AiSessionReadPort for PinnedSessions {
    async fn session_content(
        &self,
        session_id: Uuid,
    ) -> Result<Option<crate::AiSessionView>, PortError> {
        self.inner.session_content(session_id).await
    }

    async fn session_facts_for_topic(
        &self,
        topic_id: Uuid,
    ) -> Result<Vec<(Uuid, Uuid)>, PortError> {
        self.inner.session_facts_for_topic(topic_id).await
    }

    async fn session_facts(
        &self,
        session_id: Uuid,
    ) -> Result<Option<(crate::AiSessionState, u64)>, PortError> {
        self.inner.session_facts(session_id).await
    }

    async fn topic_content(
        &self,
        topic_id: Uuid,
    ) -> Result<Option<crate::TopicAiContext>, PortError> {
        self.inner.topic_content(topic_id).await
    }

    async fn current_data_processing(
        &self,
    ) -> Result<Option<(crate::DataProcessingApproved, LedgerPosition)>, PortError> {
        self.inner.current_data_processing().await
    }

    async fn expert_request_recipient(
        &self,
        session_id: Uuid,
        request_id: Uuid,
    ) -> Result<Option<Uuid>, PortError> {
        self.inner
            .expert_request_recipient(session_id, request_id)
            .await
    }

    async fn expert_exchanges_for(
        &self,
        topic_id: Uuid,
        participant: Uuid,
    ) -> Result<crate::ParticipantExpertExchanges, PortError> {
        if let Some(cached) = self.exchanges.lock().get(&(topic_id, participant)) {
            return Ok(cached.clone());
        }
        let read = self
            .inner
            .expert_exchanges_for(topic_id, participant)
            .await?;
        self.exchanges
            .lock()
            .insert((topic_id, participant), read.clone());
        Ok(read)
    }
}
