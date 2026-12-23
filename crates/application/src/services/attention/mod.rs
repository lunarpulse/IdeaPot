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
use std::{collections::BTreeMap, sync::Arc};

use ideapot_domain::notification::{
    effective_delivery, importance, notification_preferences_stream_id, AttentionCategory,
    Importance, NotificationDelivery, NotificationPreferences,
};
use ideapot_kernel::LedgerPosition;
use ideapot_wire::workbench::WORKBENCH_SCHEMA_VERSION;
use ideapot_wire::{
    AttentionCategoryWire, AttentionImportanceWire, AttentionItemWire, AttentionListWire,
    AttentionSummaryWire, ConsensusWire, NotificationSettingsWire, TopicAgreementWire,
    TopicUnderstandingWire, TopicWorkbenchWire,
};

use super::{
    access::AccessService,
    agreement::TopicAgreementService,
    ai_session::AiSessionCommandError,
    expert_request_delivery::ExpertRequestDelivery,
    understanding::TopicUnderstandingService,
    workbench::{allowed_materials, Fold, TopicWorkbenchService, WorkbenchError},
};
use crate::services::artifact_generated::GeneratedInputs;
use crate::services::{delivery, impact::CachedContent};
use crate::{
    AccessReadPort, ActorKind, ClockPort, CommitPort, ContentStorePort, DomainEvent, IdPort,
    LedgerReaderPort, PortError, Principal, TopicListPort, Uuid, WorkbenchReadPort,
    WorkbenchSnapshot,
};

mod items;
mod pinned;
mod settings;

use items::{
    claim_review_items, conditions_item, decision_premise_item, dispute_items, dissent_items,
    execution_request_items, expert_items, objection_items, premise_items, reconsideration_item,
    scope_objection_items, statement_item, understanding_item, Draft, ExpertInputs, TopicRead,
};
use pinned::{Pinned, PinnedSessions};
use settings::delivery_wire;
pub use settings::{mark_attention_read, read_notification_settings, set_notification_settings};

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
    /// A definite refusal of the request, as the closed code the screen words.
    Invalid(ideapot_wire::MessageCodeWire),
}

impl AttentionError {
    /// The closed code a server function sends to the browser.
    pub fn code(&self) -> ideapot_wire::MessageCodeWire {
        use ideapot_wire::MessageCodeWire;
        match self {
            Self::Unauthenticated => MessageCodeWire::Unauthenticated,
            Self::NotFound => MessageCodeWire::NotFound,
            Self::Denied => MessageCodeWire::Denied,
            Self::Conflict => MessageCodeWire::RequestConflict,
            Self::Storage => MessageCodeWire::Unavailable,
            Self::Invalid(code) => *code,
        }
    }
}

impl core::fmt::Display for AttentionError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(&ideapot_wire::refusal_token(self.code()))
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
        // The viewer's own records that no longer count come first (re-check,
        // state again), then importance, the newest and the key: one order for
        // the home's every topic and for one topic's overview and impact area.
        drafts.sort_by(|a, b| {
            (
                std::cmp::Reverse(a.redo),
                std::cmp::Reverse(importance(a.category)),
                std::cmp::Reverse(a.since_micros),
                a.key,
            )
                .cmp(&(
                    std::cmp::Reverse(b.redo),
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
        let (agreement_view, agreement_member_ids) = if has_decision {
            let (workbench, access, content, clock) = services();
            let (view, read_position) =
                TopicAgreementService::new(workbench, access, content, clock)
                    .read_with_member_ids(person, topic_id)
                    .await?;
            position = position.min(read_position);
            (view.view, view.member_ids)
        } else {
            (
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
                    official: None,
                    premise_candidates: Vec::new(),
                    reconsideration: None,
                },
                Vec::new(),
            )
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
        // Verified premise changes of s0, folded once for this topic read.
        let premise_changes = crate::services::premise::recorded_changes(&s0);
        let (_, reconsiderations) = crate::services::reconsideration::fold_reconsiderations(&s0)?;
        let read = TopicRead {
            viewer: person,
            topic_id,
            title: topic_title,
            s0: &s0,
            s2: &s2,
            premise_changes: &premise_changes,
            reconsiderations: &reconsiderations,
            workbench: &workbench_view,
            understanding: &understanding_view,
            agreement: &agreement_view,
            agreement_member_ids: &agreement_member_ids,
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
        items.extend(decision_premise_item(&read));
        items.extend(reconsideration_item(&read)?);
        items.extend(premise_items(&read, ports.content.as_ref()).await?);
        items.extend(execution_request_items(&read)?);
        items.extend(scope_objection_items(&read)?);
        if s0.events.iter().any(|record| {
            matches!(&record.event, DomainEvent::MaterialRegistered(event) if event.connector.is_some())
        }) {
            let connector = items::connector::connector_items(&read, &fold)?;
            // A share stopped after the snapshot lands on its own stream, so
            // the topic version above cannot show it; the ledger position,
            // which any write moves, can. An item that holds by a share is
            // never told from a snapshot older than the last write.
            if connector.share_dependent
                && s2.authorization_position != s0.access.authorization_position
            {
                return Err(AttentionError::Conflict);
            }
            items.extend(connector.items);
        }
        if s0
            .events
            .iter()
            .any(|record| matches!(record.event, DomainEvent::ClientRelay(_)))
        {
            let state = super::client_relay::fold_client_relay(&s0)?;
            let official = if state.reviews.is_empty() {
                None
            } else {
                super::official::current_official(&s0)?
            };
            items.extend(items::client_relay_items(&read, &state, official.as_ref()));
        }
        // Generated drafts and handoff records: read only when the snapshot
        // holds one, so a topic without them costs nothing here. One
        // `GeneratedInputs` serves the standing of the latest drafts and,
        // inside the delivery context, the comparison of delivered exports.
        // A failed judgement fails this topic's read; it never reads as "no
        // item".
        let has_generated = s0
            .events
            .iter()
            .any(|record| matches!(record.event, DomainEvent::GeneratedArtifact(_)));
        let has_delivery = s0
            .events
            .iter()
            .any(|record| matches!(record.event, DomainEvent::Delivery(_)));
        if has_generated || has_delivery {
            let cache = CachedContent::new(ports.content.as_ref());
            let state = if has_delivery {
                Some(delivery::fold_delivery(&s0)?)
            } else {
                None
            };
            // Only what this viewer may be told is judged: a topic's other
            // exports cost this member nothing.
            let (pending, heads) = state
                .as_ref()
                .map(|state| items::artifacts::viewer_exports(&read, state))
                .unwrap_or_default();
            let review = has_generated && items::artifacts::is_related_member(&read);
            let context = if heads.is_empty() {
                None
            } else {
                Some(delivery::Context::of(person, &s0, &cache)?)
            };
            let own_inputs = if review && context.is_none() {
                Some(GeneratedInputs::of(&s0, person)?)
            } else {
                None
            };
            let inputs = context
                .as_ref()
                .map(|context| &context.inputs)
                .or(own_inputs.as_ref());
            let impacts = match inputs {
                Some(inputs) => items::artifacts::shared_impacts(
                    &read,
                    inputs,
                    review,
                    state.as_ref().map(|state| (state, heads.as_slice())),
                )?,
                None => Vec::new(),
            };
            if let Some(inputs) = inputs.filter(|_| review) {
                let drafts =
                    items::artifacts::drafts_needing_review(&read, inputs, &cache, &impacts)
                        .await?;
                items.extend(items::artifacts::artifact_items(&read, &drafts)?);
            }
            if let Some(state) = &state {
                let compared = match &context {
                    Some(context) => {
                        delivery::compare::structure_with(context, &cache, state, &heads, &impacts)
                            .await?
                    }
                    None => BTreeMap::new(),
                };
                items.extend(items::artifacts::delivery_items(
                    &read, state, &pending, &compared,
                )?);
            }
        }
        Ok(TopicResult { items, position })
    }
}

fn empty_workbench(topic_id: Uuid, topic_version: u64, now: i64) -> TopicWorkbenchWire {
    TopicWorkbenchWire {
        schema_version: WORKBENCH_SCHEMA_VERSION,
        topic_id,
        title: String::new(),
        purpose: String::new(),
        purpose_version: 0,
        purpose_change: None,
        profile: Default::default(),
        topic_version,
        read_at_micros: now,
        related_members: Vec::new(),
        invariants: Vec::new(),
        materials: Vec::new(),
        claims: Vec::new(),
        client_statements: Vec::new(),
        relations: Vec::new(),
        summary: Vec::new(),
        inaccessible_evidence_count: 0,
        pending_deletions: Vec::new(),
    }
}
