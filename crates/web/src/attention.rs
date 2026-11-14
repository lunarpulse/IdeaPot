// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The viewer's own attention list (S-01 for every topic, S-02 for one topic)
//! and the personal "Your notifications" settings on S-12.
//!
//! Items are fixed sentences computed by the server from the viewer's own
//! authorized reads. Read marks and settings only change how new items are
//! announced: they never remove an item, and nothing here records
//! understanding, stance or agreement. All state lives in memory under the
//! epoch-keyed protected routes, so an access recheck clears it.
use crate::controls::{FeedbackMessage, Tone};
use crate::i18n::{use_text, Msg, Text};
use crate::workbench::utc;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    AttentionCategoryWire, AttentionImportanceWire, AttentionItemWire, AttentionLinkWire,
    AttentionListWire, AttentionPremiseWire, AttentionScreenWire, AttentionSummaryWire, ChangeKind,
    MarkAttentionReadWire, NotificationDeliveryWire, NotificationSettingsWire,
    SetNotificationSettingsWire,
};
use std::borrow::Cow;
use std::collections::BTreeSet;

/// Every change that can create, change or end an attention item.
const ATTENTION_KINDS: &[ChangeKind] = &[
    ChangeKind::Topic,
    ChangeKind::Material,
    ChangeKind::Claim,
    ChangeKind::AiSession,
    ChangeKind::ExpertRequest,
    ChangeKind::Understanding,
    ChangeKind::Agreement,
    // A judgment request opens with a reconsideration (`Agreement`); stating
    // the judgment (`Execution`) ends the judge's item.
    ChangeKind::Execution,
    // A participation objection, its judgments and its decision create and
    // end the judgment-request, unresolved and result items.
    ChangeKind::ParticipationScope,
    // An unmarked client answer or review response, and a correction or later
    // statement that does not advance the context, change only the client
    // relay records; marked ones also change `Topic` and `Agreement`.
    ChangeKind::ClientRelay,
    // Every concept record (a concept, meaning, relation or link recorded,
    // corrected or retracted) wakes the list; only a meaning correction that
    // reaches a claim or the decision context can create review and impact
    // items.
    ChangeKind::Concept,
    // A draft's standing and the latest draft change with the generated
    // artifacts; an export, a delivery statement and a re-delivery link
    // create and end the pending-delivery and changed-delivery items.
    ChangeKind::Artifact,
    ChangeKind::Delivery,
];

#[cfg(feature = "server")]
async fn authenticated() -> Result<ideapot_application::Principal, ServerFnError> {
    crate::routes::request_principal(crate::app_state::app_state().identity.as_ref())
        .await
        .ok_or_else(|| ServerFnError::new("unauthenticated"))
}

#[cfg(feature = "server")]
fn attention_failure(error: ideapot_application::AttentionError) -> ServerFnError {
    ServerFnError::new(error.wire_message())
}

#[cfg(feature = "server")]
fn read_ports(
    state: &crate::app_state::AppState,
) -> Result<ideapot_application::AttentionReadPorts<'_>, ServerFnError> {
    let unavailable = || ServerFnError::new("session unavailable");
    Ok(ideapot_application::AttentionReadPorts {
        topic_list: state.topic_list.clone().ok_or_else(unavailable)?,
        access: state.topic_access.clone().ok_or_else(unavailable)?,
        workbench: state.workbench_read.clone().ok_or_else(unavailable)?,
        sessions: state.ai_session_read.clone(),
        content: state.topic_content.clone().ok_or_else(unavailable)?,
        ledger: state.ledger_reader.as_ref(),
        clock: state.clock_port.clone(),
    })
}

#[cfg(feature = "server")]
fn command_ports(
    state: &crate::app_state::AppState,
) -> Result<ideapot_application::AttentionCommandPorts<'_>, ServerFnError> {
    Ok(ideapot_application::AttentionCommandPorts {
        commit: state
            .topic_commit
            .as_deref()
            .ok_or_else(|| ServerFnError::new("session unavailable"))?,
        ledger: state.ledger_reader.as_ref(),
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

/// The viewer's attention list for every topic (`topic_id` absent, S-01) or
/// one topic (S-02), reflecting at least `minimum`. A non-member topic and an
/// unknown or unparseable one are the same "not found".
#[server]
pub async fn read_attention_reflected(
    topic_id: Option<String>,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<AttentionListWire>, ServerFnError> {
    let principal = authenticated().await?;
    let scope = topic_id
        .as_deref()
        .map(Uuid::parse_str)
        .transpose()
        .map_err(|_| ServerFnError::new("not found"))?;
    let state = crate::app_state::app_state();
    let service = ideapot_application::AttentionService {
        ports: read_ports(state)?,
    };
    let (list, position) = service
        .read_reflected(&principal, scope)
        .await
        .map_err(attention_failure)?;
    crate::live_updates::reflected(list, position, minimum)
}

/// The signed-in person's own notification settings; defaults when unset.
#[server]
pub async fn read_notification_settings() -> Result<NotificationSettingsWire, ServerFnError> {
    let principal = authenticated().await?;
    let state = crate::app_state::app_state();
    ideapot_application::read_notification_settings(state.ledger_reader.as_ref(), &principal)
        .await
        .map_err(attention_failure)
}

/// Stores the signed-in person's own settings; no topic access is involved.
#[server]
pub async fn set_notification_settings(
    request: SetNotificationSettingsWire,
) -> Result<NotificationSettingsWire, ServerFnError> {
    let principal = authenticated().await?;
    let state = crate::app_state::app_state();
    ideapot_application::set_notification_settings(
        command_ports(state)?,
        &principal,
        request.expert_requests,
        request.changes_affecting_me,
        request.command_id,
    )
    .await
    .map_err(attention_failure)
}

/// Marks items of the viewer's current list as read. Someone else's, unknown
/// and no longer listed keys are the same "not found".
#[server]
pub async fn mark_attention_read(request: MarkAttentionReadWire) -> Result<(), ServerFnError> {
    let principal = authenticated().await?;
    let state = crate::app_state::app_state();
    ideapot_application::mark_attention_read(
        command_ports(state)?,
        read_ports(state)?,
        &principal,
        request.topic_id,
        request.item_keys,
        request.command_id,
    )
    .await
    .map_err(attention_failure)
}

pub(crate) fn category_label(t: Text, category: AttentionCategoryWire) -> Cow<'static, str> {
    t.get(match category {
        AttentionCategoryWire::ExpertRequests => Msg::AttentionCategoryExpertRequests,
        AttentionCategoryWire::ChangesAffectingMe => Msg::AttentionCategoryChanges,
        AttentionCategoryWire::DissentAndPremises => Msg::AttentionCategoryDissent,
    })
}

pub(crate) fn importance_label(t: Text, importance: AttentionImportanceWire) -> Cow<'static, str> {
    t.get(match importance {
        AttentionImportanceWire::High => Msg::AttentionImportanceHigh,
        AttentionImportanceWire::Normal => Msg::AttentionImportanceNormal,
    })
}

pub(crate) fn delivery_label(t: Text, delivery: NotificationDeliveryWire) -> Cow<'static, str> {
    t.get(match delivery {
        NotificationDeliveryWire::Immediate => Msg::AttentionDeliveryImmediate,
        NotificationDeliveryWire::DailySummary => Msg::AttentionDeliveryDaily,
    })
}

fn settings_line(t: Text, settings: &NotificationSettingsWire) -> String {
    t.get(Msg::AttentionSettings {
        expert_requests: delivery_label(t, settings.expert_requests).into_owned(),
        changes: delivery_label(t, settings.changes_affecting_me).into_owned(),
    })
    .into_owned()
}

fn summary_line(t: Text, summary: &AttentionSummaryWire) -> String {
    t.get(Msg::AttentionSummary {
        day: summary.day.clone(),
        category: category_label(t, summary.category).into_owned(),
        count: summary.count,
    })
    .into_owned()
}

fn premise_line(t: Text, premise: &AttentionPremiseWire) -> String {
    t.get(Msg::AttentionPremise {
        state: premise.state.clone(),
        previous: premise
            .previous_state
            .clone()
            .filter(|previous| *previous != premise.state),
        condition: premise.condition.clone(),
    })
    .into_owned()
}

/// An empty text means the current decision wording has no conditions.
fn conditions_line(t: Text, conditions: &str) -> String {
    t.get(Msg::AttentionConditions(conditions.to_owned()))
        .into_owned()
}

/// S-01 links open the item's topic screen; S-02 links stay on it. Impact,
/// client relay, generated artifact and handoff links open that topic's S-09
/// row, S-11 record, S-10 draft or handoff record from either list.
pub(crate) fn link_href(home: bool, topic_id: Uuid, link: &AttentionLinkWire) -> String {
    match link.screen {
        AttentionScreenWire::Impact => {
            format!("{}#{}", crate::impact::impact_href(topic_id), link.anchor)
        }
        AttentionScreenWire::ClientRelay => format!(
            "{}#{}",
            crate::client_relay::client_relay_href(topic_id),
            link.anchor
        ),
        AttentionScreenWire::Artifacts => format!(
            "{}#{}",
            crate::artifacts::artifacts_href(topic_id),
            link.anchor
        ),
        AttentionScreenWire::Handoff => format!(
            "{}#{}",
            crate::artifacts::handoff::handoff_href(topic_id),
            link.anchor
        ),
        // The topic list names the topic's screen with its path; the topic's
        // own overview reaches the area that shows the record.
        AttentionScreenWire::Topic if home => crate::topic_links::anchor_path(
            &topic_id.to_string(),
            &crate::topic_links::record_link_anchor(&link.anchor),
            crate::workspace_nav::Area::Overview,
        ),
        AttentionScreenWire::Topic => crate::topic_links::anchor_href(
            &topic_id.to_string(),
            &crate::topic_links::record_link_anchor(&link.anchor),
            crate::workspace_nav::Area::Overview,
        ),
    }
}

fn delivers_immediately(
    settings: &NotificationSettingsWire,
    category: AttentionCategoryWire,
) -> bool {
    match category {
        AttentionCategoryWire::ExpertRequests => {
            settings.expert_requests == NotificationDeliveryWire::Immediate
        }
        AttentionCategoryWire::ChangesAffectingMe => {
            settings.changes_affecting_me == NotificationDeliveryWire::Immediate
        }
        AttentionCategoryWire::DissentAndPremises => true,
    }
}

/// The live announcement for one reflected read and the keys seen so far on
/// this screen. The first read (`seen == None`) announces nothing; later reads
/// announce the most recent item that appears for the first time and is to be
/// announced immediately, and otherwise clear the announcement.
pub(crate) fn announce(
    t: Text,
    seen: Option<&BTreeSet<String>>,
    list: &AttentionListWire,
) -> (String, BTreeSet<String>) {
    let text = seen
        .and_then(|seen| {
            list.items
                .iter()
                .filter(|item| {
                    item.announce
                        && delivers_immediately(&list.settings, item.category)
                        && !seen.contains(&item.item_key)
                })
                .max_by(|a, b| {
                    a.since_micros
                        .cmp(&b.since_micros)
                        .then_with(|| b.item_key.cmp(&a.item_key))
                })
        })
        .map(|item| {
            t.get(Msg::AttentionNewForYou {
                category: category_label(t, item.category).into_owned(),
                reason: item.reason.clone(),
            })
            .into_owned()
        })
        .unwrap_or_default();
    let mut next = seen.cloned().unwrap_or_default();
    next.extend(list.items.iter().map(|item| item.item_key.clone()));
    (text, next)
}

/// Server messages that hide the section (S-01 without a session, S-02
/// without access). They stay string comparisons until this surface migrates
/// to coded refusals (see the deferred-work list).
const UNAUTHENTICATED_MESSAGE: &str = "unauthenticated";
const NOT_FOUND_MESSAGE: &str = "not found";

/// What one attention read holds. The topic overview reads once and shows the
/// first item as its next step and the others as the list.
#[derive(Clone, PartialEq)]
pub(crate) struct AttentionState {
    pub(crate) home: bool,
    /// The last applied list.
    pub(crate) list: Option<AttentionListWire>,
    pub(crate) failed: bool,
    /// The server answered that the section must not show (no session, no
    /// access): the screen already says the topic is unavailable.
    pub(crate) hidden: bool,
    pub(crate) announcement: String,
    pub(crate) retry: Callback<()>,
    pub(crate) committed: Callback<()>,
}

/// The attention read: S-01 (`topic_id` absent, every topic) or S-02 (that
/// topic only).
pub(crate) fn use_attention(topic_id: Option<String>) -> AttentionState {
    let home = topic_id.is_none();
    let t = use_text();
    let mut live = use_context::<crate::live_updates::LiveState>();
    let minimum = crate::live_updates::use_minimum(topic_id.clone(), ATTENTION_KINDS);
    let mut reload = use_signal(|| 0_u64);
    let mut resource = use_resource(use_reactive!(|topic_id| {
        let _ = reload();
        let minimum = minimum();
        async move {
            // A burst of changes restarts this read; waiting briefly first lets
            // only the last one of the burst reach the server.
            #[cfg(feature = "web")]
            if minimum.is_some() {
                gloo_timers::future::TimeoutFuture::new(300).await;
            }
            let result = crate::live_updates::read_reflected(|| {
                read_attention_reflected(topic_id.clone(), minimum.clone())
            })
            .await;
            if let Ok((_, cursor)) = &result {
                if minimum.is_some() {
                    live.applied.set(Some(cursor.clone()));
                }
            }
            result
        }
    }));
    let mut snapshot = use_signal(|| None::<AttentionListWire>);
    // Only a new read replaces the list and its announcement.
    let mut applied = use_signal(|| None::<(AttentionListWire, String)>);
    let mut seen = use_signal(|| None::<BTreeSet<String>>);
    let mut announcement = use_signal(String::new);
    let retry = use_callback(move |()| resource.restart());
    let committed = use_callback(move |()| reload += 1);
    let response = resource.read();
    // S-01 without a session and S-02 without access show no section: the
    // topic screen already says the topic is unavailable.
    let hidden_message = if home {
        UNAUTHENTICATED_MESSAGE
    } else {
        NOT_FOUND_MESSAGE
    };
    let hidden = matches!(
        &*response,
        Some(Err(ServerFnError::ServerError { message, .. })) if message == hidden_message
    );
    match &*response {
        Some(Ok(value)) => {
            if applied.peek().as_ref() != Some(value) {
                applied.set(Some(value.clone()));
                let (text, next) = announce(t, seen.peek().as_ref(), &value.0);
                seen.set(Some(next));
                announcement.set(text);
                snapshot.set(Some(value.0.clone()));
            }
        }
        _ if hidden && snapshot.peek().is_some() => {
            applied.set(None);
            seen.set(None);
            announcement.set(String::new());
            snapshot.set(None);
        }
        _ => {}
    }
    AttentionState {
        home,
        list: snapshot(),
        failed: matches!(&*response, Some(Err(_))),
        hidden,
        announcement: announcement(),
        retry,
        committed,
    }
}

/// S-01 (`topic_id` absent, every topic) or S-02 (that topic only).
#[component]
pub fn AttentionList(topic_id: Option<String>) -> Element {
    let state = use_attention(topic_id);
    if state.hidden {
        return rsx! {};
    }
    rsx! {
        AttentionSection {
            home: state.home,
            list: state.list,
            failed: state.failed,
            announcement: state.announcement,
            onretry: move |_| state.retry.call(()),
            oncommitted: move |_| state.committed.call(()),
            skip_first: false,
        }
    }
}

/// Per-section state of the read-mark commands; a failed command is retried
/// with the same command id for the same keys.
#[derive(Clone, Copy, PartialEq)]
struct MarkUi {
    pending: Signal<bool>,
    outcome: Signal<Option<bool>>,
    retry: Signal<Option<MarkAttentionReadWire>>,
    oncommitted: EventHandler<()>,
}

impl MarkUi {
    fn mark(mut self, scope: Option<Uuid>, item_keys: Vec<String>) {
        if *self.pending.peek() || item_keys.is_empty() {
            return;
        }
        let request = self
            .retry
            .peek()
            .clone()
            .filter(|request| request.topic_id == scope && request.item_keys == item_keys)
            .unwrap_or_else(|| MarkAttentionReadWire {
                command_id: Uuid::now_v7(),
                topic_id: scope,
                item_keys,
            });
        self.retry.set(Some(request.clone()));
        self.pending.set(true);
        self.outcome.set(None);
        spawn(async move {
            match mark_attention_read(request).await {
                Ok(()) => {
                    self.retry.set(None);
                    self.outcome.set(Some(true));
                    self.oncommitted.call(());
                }
                Err(_) => {
                    self.outcome.set(Some(false));
                    // A key that vanished is the usual cause: show the current list.
                    self.oncommitted.call(());
                }
            }
            self.pending.set(false);
        });
    }
}

#[component]
pub(crate) fn AttentionSection(
    home: bool,
    list: Option<AttentionListWire>,
    failed: bool,
    announcement: String,
    onretry: EventHandler<()>,
    oncommitted: EventHandler<()>,
    /// The first item is shown elsewhere (the overview's next step).
    skip_first: bool,
) -> Element {
    let t = use_text();
    let ui = MarkUi {
        pending: use_signal(|| false),
        outcome: use_signal(|| None),
        retry: use_signal(|| None),
        oncommitted,
    };
    let pending = (ui.pending)();
    rsx! {
        section {
            class: "mt-6 rounded border border-rule bg-surface-card p-4",
            "aria-labelledby": "attention-heading",
            "data-component": "attention-list",
            h2 { id: "attention-heading", class: "text-doc-h3 text-ink", "{t.get(Msg::AttentionHeading)}" }
            p { class: "mt-2 text-ui text-ink-soft",
                "{t.get(Msg::AttentionIntro)}"
            }
            p { id: "attention-announcement", "aria-live": "polite", class: "mt-2 text-doc-body text-ink", "{announcement}" }
            if failed {
                p { role: "alert", class: "mt-3 text-doc-body text-danger", "{t.get(Msg::AttentionLoadFailed)}" }
                button {
                    r#type: "button",
                    class: "mt-2 rounded border border-border-default px-4 py-3 text-ink",
                    onclick: move |_| onretry.call(()),
                    "{t.get(Msg::AttentionRetry)}"
                }
            }
            if let Some(list) = list {
                p { class: "mt-3 text-ui text-ink-soft", "{settings_line(t, &list.settings)}" }
                if home {
                    p { class: "text-ui text-ink-soft", "{t.get(Msg::AttentionChangeHint)}" }
                } else if let Some(scope) = list.scope_topic_id {
                    p { class: "text-ui",
                        a { class: "underline", href: "/topics/{scope}/sharing-settings#notification-settings-heading", "{t.get(Msg::AttentionNotificationSettingsLink)}" }
                    }
                }
                if !list.summaries.is_empty() {
                    ul { "aria-label": "{t.get(Msg::AttentionDailySummariesLabel)}", class: "mt-3 flex flex-col gap-1",
                        for summary in list.summaries.iter() {
                            li { class: "text-doc-body", "{summary_line(t, summary)}" }
                        }
                    }
                }
                if list.items.is_empty() {
                    p { class: "mt-3 text-doc-body", "{t.get(Msg::AttentionNothing)}" }
                } else if skip_first && list.items.len() == 1 {
                    p { class: "mt-3 text-doc-body", "{t.get(Msg::AttentionNoOther)}" }
                } else {
                    ul { "aria-label": "{t.get(Msg::AttentionItemsLabel)}", class: "mt-3 flex flex-col gap-4",
                        for item in list.items.iter().skip(usize::from(skip_first)) {
                            AttentionItem {
                                key: "{item.item_key}",
                                home,
                                scope: list.scope_topic_id,
                                item: item.clone(),
                                pending,
                                ui,
                            }
                        }
                    }
                }
                if list.items.iter().any(|item| !item.read) {
                    button {
                        r#type: "button",
                        class: "mt-3 rounded border border-border-default px-4 py-3 text-ink",
                        disabled: pending,
                        onclick: {
                            let scope = list.scope_topic_id;
                            let keys: Vec<String> = list.items.iter().filter(|item| !item.read).map(|item| item.item_key.clone()).collect();
                            move |_| ui.mark(scope, keys.clone())
                        },
                        "{t.get(Msg::AttentionMarkAll)}"
                    }
                }
            } else if !failed {
                p { class: "mt-3 text-doc-body text-ink-soft", "{t.get(Msg::AttentionLoading)}" }
            }
            match (ui.outcome)() {
                Some(true) => rsx! { p { role: "status", class: "mt-3 text-doc-body text-ink-soft", "{t.get(Msg::AttentionMarked)}" } },
                Some(false) => rsx! { p { role: "alert", class: "mt-3 text-doc-body text-danger", "{t.get(Msg::AttentionMarkFailed)}" } },
                None => rsx! {},
            }
        }
    }
}

/// One attention item shown on its own (the overview's next step), with its
/// own read-mark state.
#[component]
pub(crate) fn AttentionFirstItem(
    scope: Option<Uuid>,
    item: AttentionItemWire,
    oncommitted: EventHandler<()>,
) -> Element {
    let ui = MarkUi {
        pending: use_signal(|| false),
        outcome: use_signal(|| None),
        retry: use_signal(|| None),
        oncommitted,
    };
    let t = use_text();
    let pending = (ui.pending)();
    rsx! {
        ul { class: "item-list",
            AttentionItem { key: "{item.item_key}", home: false, scope, item, pending, ui }
        }
        match (ui.outcome)() {
            Some(true) => rsx! {
                FeedbackMessage {
                    id: "next-step-mark-outcome",
                    tone: Tone::Success,
                    text: t.get(Msg::AttentionMarked).into_owned(),
                }
            },
            Some(false) => rsx! {
                FeedbackMessage {
                    id: "next-step-mark-outcome",
                    tone: Tone::Error,
                    text: t.get(Msg::AttentionMarkFailed).into_owned(),
                }
            },
            None => rsx! {},
        }
    }
}

#[component]
fn AttentionItem(
    home: bool,
    scope: Option<Uuid>,
    item: AttentionItemWire,
    pending: bool,
    ui: MarkUi,
) -> Element {
    let t = use_text();
    let reason_id = format!("attention-reason-{}", item.item_key);
    let heading = format!(
        "{} · {}",
        importance_label(t, item.importance),
        category_label(t, item.category)
    );
    let key = item.item_key.clone();
    rsx! {
        li { class: "rounded border border-rule p-3", "data-item-key": "{item.item_key}",
            p { class: "font-semibold", "{heading}" }
            if home { p { "{t.get(Msg::AttentionTopic(item.topic_title.clone()))}" } }
            p { id: "{reason_id}", "{t.get(Msg::AttentionReason(item.reason.clone()))}" }
            p { "{t.get(Msg::AttentionImpact(item.impact.clone()))}" }
            p { "{t.get(Msg::AttentionAction(item.action.clone()))}" }
            if let Some(premise) = &item.premise { p { "{premise_line(t, premise)}" } }
            if let Some(conditions) = &item.conditions { p { "{conditions_line(t, conditions)}" } }
            p { class: "text-ui-meta text-ink-faint", "{t.get(Msg::AttentionSince(utc(item.since_micros)))}" }
            p { if item.read { "{t.get(Msg::AttentionRead)}" } else { "{t.get(Msg::AttentionUnread)}" } }
            for link in item.links.iter() {
                crate::topic_links::InAppLink { class: "block underline".to_owned(), href: link_href(home, item.topic_id, link), "{link.label}" }
            }
            if !item.read {
                button {
                    r#type: "button",
                    class: "mt-2 rounded border border-border-default px-4 py-3 text-ink",
                    "aria-describedby": "{reason_id}",
                    disabled: pending,
                    onclick: move |_| ui.mark(scope, vec![key.clone()]),
                    "{t.get(Msg::AttentionMarkRead)}"
                }
            }
        }
    }
}

/// S-12 "Your notifications": the signed-in person's own settings.
#[component]
pub fn NotificationSettings() -> Element {
    let mut settings = use_resource(|| async move { read_notification_settings().await });
    let (current, failed) = match &*settings.read() {
        Some(Ok(current)) => (Some(*current), false),
        Some(Err(_)) => (None, true),
        None => (None, false),
    };
    rsx! {
        NotificationSettingsSection { current, failed, onretry: move |_| settings.restart() }
    }
}

#[component]
fn NotificationSettingsSection(
    current: Option<NotificationSettingsWire>,
    failed: bool,
    onretry: EventHandler<()>,
) -> Element {
    rsx! {
        section {
            class: "mt-8 rounded border border-rule p-4",
            "aria-labelledby": "notification-settings-heading",
            "data-component": "notification-settings",
            h2 { id: "notification-settings-heading", class: "text-doc-h3", "Your notifications" }
            p { class: "mt-2",
                "These settings are yours and apply to all your topics. They only change how new items are announced: your attention list always shows every item you can act on, and no setting widens what you can see."
            }
            if let Some(current) = current {
                NotificationSettingsForm { current }
            } else if failed {
                p { role: "alert", class: "mt-3 text-danger", "Notification settings could not be loaded." }
                button { r#type: "button", class: "mt-2 underline", onclick: move |_| onretry.call(()), "Retry notification settings" }
            } else {
                p { class: "mt-3", "Loading notification settings…" }
            }
        }
    }
}

#[component]
fn NotificationSettingsForm(current: NotificationSettingsWire) -> Element {
    let mut expert_requests = use_signal(|| current.expert_requests);
    let mut changes_affecting_me = use_signal(|| current.changes_affecting_me);
    let mut retry = use_signal(|| None::<SetNotificationSettingsWire>);
    let mut pending = use_signal(|| false);
    let mut outcome = use_signal(|| None::<bool>);
    rsx! {
        form { "aria-label": "Your notification settings", class: "mt-4 flex flex-col gap-4",
            onsubmit: move |event| {
                event.prevent_default();
                if pending() { return; }
                let (experts, changes) = (expert_requests(), changes_affecting_me());
                let request = retry()
                    .filter(|request| request.expert_requests == experts && request.changes_affecting_me == changes)
                    .unwrap_or_else(|| SetNotificationSettingsWire {
                        command_id: Uuid::now_v7(),
                        expert_requests: experts,
                        changes_affecting_me: changes,
                    });
                retry.set(Some(request));
                pending.set(true);
                outcome.set(None);
                spawn(async move {
                    match set_notification_settings(request).await {
                        Ok(saved) => {
                            retry.set(None);
                            expert_requests.set(saved.expert_requests);
                            changes_affecting_me.set(saved.changes_affecting_me);
                            outcome.set(Some(true));
                        }
                        Err(_) => outcome.set(Some(false)),
                    }
                    pending.set(false);
                });
            },
            DeliveryChoice { legend: "Expert requests", name: "notification-expert-requests", value: expert_requests, onchanged: move |_| outcome.set(None) }
            DeliveryChoice { legend: "Changes that affect you", name: "notification-changes-affecting-me", value: changes_affecting_me, onchanged: move |_| outcome.set(None) }
            p { "Dissent and conditional premises: always shown immediately. This cannot be turned off." }
            button { r#type: "submit", class: "rounded border border-rule px-4 py-3", disabled: pending(), "Save notification settings" }
        }
        match outcome() {
            Some(true) => rsx! { p { role: "status", class: "mt-3", "Notification settings saved." } },
            Some(false) => rsx! { p { role: "alert", class: "mt-3 text-danger", "Notification settings could not be saved. Try again." } },
            None => rsx! {},
        }
    }
}

#[component]
fn DeliveryChoice(
    legend: &'static str,
    name: &'static str,
    mut value: Signal<NotificationDeliveryWire>,
    onchanged: EventHandler<()>,
) -> Element {
    rsx! {
        fieldset { class: "flex flex-col gap-2",
            legend { "{legend}" }
            label { class: "flex items-center gap-2",
                input {
                    r#type: "radio",
                    name,
                    value: "immediate",
                    checked: value() == NotificationDeliveryWire::Immediate,
                    onchange: move |_| { value.set(NotificationDeliveryWire::Immediate); onchanged.call(()); },
                }
                "Immediately"
            }
            label { class: "flex items-center gap-2",
                input {
                    r#type: "radio",
                    name,
                    value: "daily_summary",
                    checked: value() == NotificationDeliveryWire::DailySummary,
                    onchange: move |_| { value.set(NotificationDeliveryWire::DailySummary); onchanged.call(()); },
                }
                "Once a day, as a one-line summary"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TITLE: &str = "Pilot onboarding topic";

    fn en() -> Text {
        Text::new(crate::i18n::UiLocale::En)
    }

    fn render<P: Clone + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn settings(
        expert_requests: NotificationDeliveryWire,
        changes_affecting_me: NotificationDeliveryWire,
    ) -> NotificationSettingsWire {
        NotificationSettingsWire {
            expert_requests,
            changes_affecting_me,
        }
    }

    fn immediate() -> NotificationSettingsWire {
        settings(
            NotificationDeliveryWire::Immediate,
            NotificationDeliveryWire::Immediate,
        )
    }

    fn item(key: &str, category: AttentionCategoryWire, since_micros: i64) -> AttentionItemWire {
        AttentionItemWire {
            item_key: key.repeat(64 / key.len()),
            category,
            importance: if category == AttentionCategoryWire::DissentAndPremises {
                AttentionImportanceWire::High
            } else {
                AttentionImportanceWire::Normal
            },
            topic_id: Uuid::from_u128(7),
            topic_title: TITLE.into(),
            reason: format!("Reason {key}."),
            impact: format!("Impact {key}."),
            action: format!("Action {key}."),
            premise: None,
            conditions: None,
            links: vec![AttentionLinkWire {
                label: "Open the request".into(),
                anchor: "incoming-expert-question-r1".into(),
                screen: AttentionScreenWire::Topic,
            }],
            since_micros,
            read: false,
            announce: true,
        }
    }

    fn list(
        scope: Option<Uuid>,
        settings: NotificationSettingsWire,
        items: Vec<AttentionItemWire>,
    ) -> AttentionListWire {
        AttentionListWire {
            schema_version: 1,
            scope_topic_id: scope,
            read_at_micros: 0,
            settings,
            summaries: Vec::new(),
            items,
        }
    }

    #[component]
    fn SectionHarness(
        home: bool,
        list: Option<AttentionListWire>,
        failed: bool,
        announcement: String,
    ) -> Element {
        rsx! {
            AttentionSection {
                home,
                list,
                failed,
                announcement,
                onretry: move |_: ()| {},
                oncommitted: move |_: ()| {},
                skip_first: false,
            }
        }
    }

    fn render_section(home: bool, list: AttentionListWire) -> String {
        render(
            SectionHarness,
            SectionHarnessProps {
                home,
                list: Some(list),
                failed: false,
                announcement: String::new(),
            },
        )
    }

    fn assert_in_order(html: &str, texts: &[&str]) {
        let mut from = 0;
        for text in texts {
            let at = html[from..]
                .find(text)
                .unwrap_or_else(|| panic!("{text} missing after {from}: {html}"));
            from += at + text.len();
        }
    }

    fn assert_quiet(html: &str) {
        for absent in ["<article", "role=\"status\"", "role=\"alert\""] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    fn full_item() -> AttentionItemWire {
        let mut full = item("a", AttentionCategoryWire::ExpertRequests, 2_000_000);
        full.premise = Some(AttentionPremiseWire {
            state: "Conditional assumption".into(),
            previous_state: Some("If premise".into()),
            condition: None,
        });
        full.conditions = Some("Keep the pilot small".into());
        full
    }

    #[test]
    fn s01_item_lines_follow_the_contract_order_with_topic_and_absolute_links() {
        let scope = None;
        let html = render_section(true, list(scope, immediate(), vec![full_item()]));
        let key = "a".repeat(64);
        assert_in_order(
            &html,
            &[
                "Needs your attention",
                "Only you can see this list. It shows what you can act on now. Marking an item as read does not remove it, and nothing here records understanding, stance or agreement.",
                "id=\"attention-announcement\"",
                "Notifications: Expert requests — Immediately · Changes that affect you — Immediately · Dissent and conditional premises — Always immediately",
                "Change them under Sharing settings in any of your topics.",
                "aria-label=\"Attention items\"",
                &format!("data-item-key=\"{key}\""),
                "Normal · Expert requests",
                &format!("Topic: {TITLE}"),
                &format!("id=\"attention-reason-{key}\""),
                "Reason: Reason a.",
                "Impact: Impact a.",
                "Needed action: Action a.",
                "Premise: Conditional assumption (was If premise) · Condition: Unknown",
                "Conditions: Keep the pilot small",
                "Since 1970-01-01 00:00:02 UTC",
                "Unread",
                "href=\"/topic/00000000-0000-0000-0000-000000000007#incoming-expert-question-r1\"",
                "Open the request",
                &format!("aria-describedby=\"attention-reason-{key}\""),
                "Mark as read",
                "Mark all as read",
            ],
        );
        assert!(html.contains("aria-live=\"polite\""), "{html}");
        assert!(
            html.contains("aria-labelledby=\"attention-heading\""),
            "{html}"
        );
        assert!(html.contains("data-component=\"attention-list\""), "{html}");
        assert!(!html.contains("Notification settings<"), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn s02_items_have_no_topic_line_and_stay_on_the_topic_screen() {
        let scope = Uuid::from_u128(7);
        let html = render_section(false, list(Some(scope), immediate(), vec![full_item()]));
        assert!(!html.contains("Topic: "), "{html}");
        assert!(
            html.contains("href=\"#incoming-expert-question-r1\""),
            "{html}"
        );
        assert!(!html.contains("href=\"/topic/"), "{html}");
        assert!(
            html.contains(
                "href=\"/topics/00000000-0000-0000-0000-000000000007/sharing-settings#notification-settings-heading\""
            ),
            "{html}"
        );
        assert!(html.contains(">Notification settings</a>"), "{html}");
        assert!(
            !html.contains("Change them under Sharing settings"),
            "{html}"
        );
        assert_quiet(&html);
    }

    #[test]
    fn impact_links_open_the_s09_row_from_both_lists_after_the_existing_links() {
        let mut impact = full_item();
        impact.links.push(AttentionLinkWire {
            label: "Review the impact (S-09)".into(),
            anchor: "impact-change-v5".into(),
            screen: AttentionScreenWire::Impact,
        });
        let href = "href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v5\"";
        let home = render_section(true, list(None, immediate(), vec![impact.clone()]));
        assert_in_order(
            &home,
            &[
                "href=\"/topic/00000000-0000-0000-0000-000000000007#incoming-expert-question-r1\"",
                "Open the request",
                href,
                "Review the impact (S-09)",
                "Mark as read",
            ],
        );
        let scope = Uuid::from_u128(7);
        let topic = render_section(false, list(Some(scope), immediate(), vec![impact]));
        assert_in_order(
            &topic,
            &[
                "href=\"#incoming-expert-question-r1\"",
                "Open the request",
                href,
                "Review the impact (S-09)",
            ],
        );
        assert!(!topic.contains("href=\"#impact-change-v5\""), "{topic}");
        assert!(!topic.contains("href=\"/topic/"), "{topic}");
        assert_quiet(&home);
        assert_quiet(&topic);
    }

    #[test]
    fn no_link_is_named_like_the_topic_title() {
        for home in [true, false] {
            let html = render_section(home, list(None, immediate(), vec![full_item()]));
            assert!(!html.contains(&format!(">{TITLE}</a>")), "{html}");
        }
    }

    #[test]
    fn premise_and_conditions_lines_cover_unchanged_state_and_no_conditions() {
        let unchanged = AttentionPremiseWire {
            state: "If premise".into(),
            previous_state: Some("If premise".into()),
            condition: Some("C2-x".into()),
        };
        assert_eq!(
            premise_line(en(), &unchanged),
            "Premise: If premise · Condition: C2-x"
        );
        let first = AttentionPremiseWire {
            previous_state: None,
            ..unchanged
        };
        assert_eq!(
            premise_line(en(), &first),
            "Premise: If premise · Condition: C2-x"
        );
        assert_eq!(conditions_line(en(), ""), "Conditions: None");
        let mut decision = item("d", AttentionCategoryWire::DissentAndPremises, 1);
        decision.conditions = Some(String::new());
        let html = render_section(false, list(None, immediate(), vec![decision]));
        assert!(
            html.contains("Important · Dissent and conditional premises"),
            "{html}"
        );
        assert!(html.contains("Conditions: None"), "{html}");
        assert!(!html.contains("Premise:"), "{html}");
    }

    #[test]
    fn read_items_keep_their_place_without_mark_buttons() {
        let mut read = item("b", AttentionCategoryWire::ChangesAffectingMe, 1);
        read.read = true;
        let html = render_section(false, list(None, immediate(), vec![read]));
        assert!(html.contains(">Read<"), "{html}");
        assert!(!html.contains("Unread"), "{html}");
        assert!(!html.contains("Mark as read"), "{html}");
        assert!(!html.contains("Mark all as read"), "{html}");
    }

    #[test]
    fn empty_list_summaries_loading_and_failure() {
        let mut empty = list(
            None,
            settings(
                NotificationDeliveryWire::DailySummary,
                NotificationDeliveryWire::Immediate,
            ),
            Vec::new(),
        );
        empty.summaries = vec![AttentionSummaryWire {
            category: AttentionCategoryWire::ExpertRequests,
            day: "2026-10-31".into(),
            count: 2,
        }];
        let html = render_section(true, empty);
        for text in [
            "Nothing needs your attention right now.",
            "Notifications: Expert requests — Once a day · Changes that affect you — Immediately",
            "aria-label=\"Daily summaries\"",
            "Daily summary for 2026-10-31 UTC — Expert requests: 2 item(s) from that day still need your attention.",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(!html.contains("Mark all as read"), "{html}");
        assert_quiet(&html);

        let loading = render(
            SectionHarness,
            SectionHarnessProps {
                home: true,
                list: None,
                failed: false,
                announcement: String::new(),
            },
        );
        assert!(loading.contains("Loading attention items…"), "{loading}");
        assert_quiet(&loading);

        let failed = render(
            SectionHarness,
            SectionHarnessProps {
                home: true,
                list: None,
                failed: true,
                announcement: String::new(),
            },
        );
        assert!(failed.contains("role=\"alert\""), "{failed}");
        assert!(
            failed.contains("Attention items could not be loaded."),
            "{failed}"
        );
        assert!(
            failed.contains(">Retry attention items</button>"),
            "{failed}"
        );
        assert!(!failed.contains("Loading attention items"), "{failed}");
    }

    #[test]
    fn first_load_announces_nothing_but_remembers_every_key() {
        let current = list(
            None,
            immediate(),
            vec![item("a", AttentionCategoryWire::DissentAndPremises, 5)],
        );
        let (text, seen) = announce(en(), None, &current);
        assert_eq!(text, "");
        assert!(seen.contains(&"a".repeat(64)));
    }

    #[test]
    fn only_the_most_recent_new_announced_item_is_announced() {
        let first = list(
            None,
            immediate(),
            vec![item("a", AttentionCategoryWire::ExpertRequests, 50)],
        );
        let (_, seen) = announce(en(), None, &first);
        let mut quiet = item("q", AttentionCategoryWire::ExpertRequests, 99);
        quiet.announce = false;
        let next = list(
            None,
            immediate(),
            vec![
                item("a", AttentionCategoryWire::ExpertRequests, 50),
                quiet,
                item("c", AttentionCategoryWire::ChangesAffectingMe, 9),
                item("b", AttentionCategoryWire::ExpertRequests, 5),
            ],
        );
        let (text, seen) = announce(en(), Some(&seen), &next);
        assert_eq!(text, "New for you: Changes that affect you — Reason c.");
        // The same items on the next read are no longer new.
        let (again, _) = announce(en(), Some(&seen), &next);
        assert_eq!(again, "");
    }

    #[test]
    fn daily_summary_categories_are_never_announced_but_dissent_always_is() {
        let daily = settings(
            NotificationDeliveryWire::DailySummary,
            NotificationDeliveryWire::DailySummary,
        );
        let (_, seen) = announce(en(), None, &list(None, daily, Vec::new()));
        let mut expert = item("e", AttentionCategoryWire::ExpertRequests, 10);
        expert.announce = false;
        // Even a stray announce flag does not override a daily summary.
        let changes = item("c", AttentionCategoryWire::ChangesAffectingMe, 20);
        let (text, _) = announce(
            en(),
            Some(&seen),
            &list(None, daily, vec![expert.clone(), changes.clone()]),
        );
        assert_eq!(text, "");
        let dissent = item("d", AttentionCategoryWire::DissentAndPremises, 1);
        let (text, _) = announce(
            en(),
            Some(&seen),
            &list(None, daily, vec![expert, changes, dissent]),
        );
        assert_eq!(
            text,
            "New for you: Dissent and conditional premises — Reason d."
        );
    }

    #[component]
    fn SettingsHarness(current: Option<NotificationSettingsWire>, failed: bool) -> Element {
        rsx! { NotificationSettingsSection { current, failed, onretry: move |_: ()| {} } }
    }

    #[test]
    fn settings_section_offers_both_categories_and_a_fixed_dissent_line() {
        let html = render(
            SettingsHarness,
            SettingsHarnessProps {
                current: Some(settings(
                    NotificationDeliveryWire::DailySummary,
                    NotificationDeliveryWire::Immediate,
                )),
                failed: false,
            },
        );
        assert_in_order(
            &html,
            &[
                "aria-labelledby=\"notification-settings-heading\"",
                "id=\"notification-settings-heading\"",
                "Your notifications",
                "These settings are yours and apply to all your topics. They only change how new items are announced: your attention list always shows every item you can act on, and no setting widens what you can see.",
                "aria-label=\"Your notification settings\"",
                ">Expert requests</legend>",
                "Immediately",
                "Once a day, as a one-line summary",
                ">Changes that affect you</legend>",
                "Immediately",
                "Once a day, as a one-line summary",
                "Dissent and conditional premises: always shown immediately. This cannot be turned off.",
                "Save notification settings",
            ],
        );
        assert_eq!(html.matches("<fieldset").count(), 2, "{html}");
        assert_eq!(html.matches("type=\"radio\"").count(), 4, "{html}");
        assert_quiet(&html);

        let failed = render(
            SettingsHarness,
            SettingsHarnessProps {
                current: None,
                failed: true,
            },
        );
        assert!(failed.contains("Your notifications"), "{failed}");
        assert!(!failed.contains("<form"), "{failed}");
        assert!(failed.contains("role=\"alert\""), "{failed}");
    }

    #[test]
    fn a_stated_execution_judgment_refreshes_the_list() {
        // A judge's statement ends the judge's execution item, and the
        // reconsideration that opens a request is an agreement change.
        for kind in [
            ChangeKind::Execution,
            ChangeKind::Agreement,
            ChangeKind::Topic,
        ] {
            assert!(ATTENTION_KINDS.contains(&kind), "{kind:?}");
        }
        assert!(!ATTENTION_KINDS.contains(&ChangeKind::Share));
    }

    #[test]
    fn a_participation_objection_refreshes_the_list() {
        assert!(ATTENTION_KINDS.contains(&ChangeKind::ParticipationScope));
    }

    #[test]
    fn a_concept_meaning_correction_refreshes_the_list() {
        assert!(ATTENTION_KINDS.contains(&ChangeKind::Concept));
    }

    #[test]
    fn client_relay_links_open_the_s11_record_from_both_lists() {
        let mut answer = item("k", AttentionCategoryWire::ChangesAffectingMe, 3);
        answer.links = vec![
            AttentionLinkWire {
                label: "Open the client statement (S-11)".into(),
                anchor: "client-statement-1".into(),
                screen: AttentionScreenWire::ClientRelay,
            },
            AttentionLinkWire {
                label: "Review the impact (S-09)".into(),
                anchor: "impact-change-v4".into(),
                screen: AttentionScreenWire::Impact,
            },
        ];
        let mut review = item("r", AttentionCategoryWire::ChangesAffectingMe, 2);
        review.links = vec![AttentionLinkWire {
            label: "Open the client response (S-11)".into(),
            anchor: "client-review-2".into(),
            screen: AttentionScreenWire::ClientRelay,
        }];
        let relay = "/topics/00000000-0000-0000-0000-000000000007/client-relay";
        let scope = Uuid::from_u128(7);
        for (home, scope) in [(true, None), (false, Some(scope))] {
            let html = render_section(
                home,
                list(scope, immediate(), vec![answer.clone(), review.clone()]),
            );
            assert_in_order(
                &html,
                &[
                    &format!("href=\"{relay}#client-statement-1\""),
                    ">Open the client statement (S-11)</a>",
                    "href=\"/topics/00000000-0000-0000-0000-000000000007/impact#impact-change-v4\"",
                    ">Review the impact (S-09)</a>",
                    &format!("href=\"{relay}#client-review-2\""),
                    ">Open the client response (S-11)</a>",
                ],
            );
            for absent in [
                "href=\"#client-",
                "href=\"/topic/00000000-0000-0000-0000-000000000007#client-",
                ">Client relay (S-11)</a>",
            ] {
                assert!(!html.contains(absent), "{absent}: {html}");
            }
            assert_quiet(&html);
        }
    }

    #[test]
    fn a_client_relay_change_refreshes_the_list() {
        // An unmarked answer or response changes only the relay records.
        assert!(ATTENTION_KINDS.contains(&ChangeKind::ClientRelay));
    }

    #[test]
    fn artifact_and_delivery_changes_refresh_the_list() {
        // A draft's standing and an export, a delivery statement or a
        // re-delivery link change the items without any other kind.
        assert!(ATTENTION_KINDS.contains(&ChangeKind::Artifact));
        assert!(ATTENTION_KINDS.contains(&ChangeKind::Delivery));
    }

    #[test]
    fn artifact_and_handoff_links_open_the_s10_record_from_both_lists() {
        let mut draft = item("d", AttentionCategoryWire::ChangesAffectingMe, 3);
        draft.links = vec![
            AttentionLinkWire {
                label: "Open the draft (S-10)".into(),
                anchor: "artifact-draft-ux-1".into(),
                screen: AttentionScreenWire::Artifacts,
            },
            AttentionLinkWire {
                label: "Review the impact (S-09)".into(),
                anchor: "impact-change-v4".into(),
                screen: AttentionScreenWire::Impact,
            },
        ];
        let mut delivery = item("e", AttentionCategoryWire::ChangesAffectingMe, 2);
        delivery.links = vec![AttentionLinkWire {
            label: "Open the delivery record (S-10)".into(),
            anchor: "handoff-record-2".into(),
            screen: AttentionScreenWire::Handoff,
        }];
        let topic = "/topics/00000000-0000-0000-0000-000000000007";
        let scope = Uuid::from_u128(7);
        for (home, scope) in [(true, None), (false, Some(scope))] {
            let html = render_section(
                home,
                list(scope, immediate(), vec![draft.clone(), delivery.clone()]),
            );
            assert_in_order(
                &html,
                &[
                    &format!("href=\"{topic}/artifacts#artifact-draft-ux-1\""),
                    ">Open the draft (S-10)</a>",
                    &format!("href=\"{topic}/impact#impact-change-v4\""),
                    ">Review the impact (S-09)</a>",
                    &format!("href=\"{topic}/handoff#handoff-record-2\""),
                    ">Open the delivery record (S-10)</a>",
                ],
            );
            for absent in [
                "href=\"#artifact-draft-",
                "href=\"#handoff-record-",
                "href=\"/topic/00000000-0000-0000-0000-000000000007#handoff-record-",
            ] {
                assert!(!html.contains(absent), "{absent}: {html}");
            }
            assert_quiet(&html);
        }
    }

    #[component]
    fn KoreanSection(home: bool, list: Option<AttentionListWire>, failed: bool) -> Element {
        use_context_provider(|| crate::i18n::UiLocale::Ko);
        rsx! { SectionHarness { home, list, failed, announcement: String::new() } }
    }

    fn text_of(html: &str) -> String {
        let mut text = String::new();
        let mut in_tag = false;
        for ch in html.chars() {
            match ch {
                '<' => {
                    in_tag = true;
                    text.push(' ');
                }
                '>' => in_tag = false,
                _ if !in_tag => text.push(ch),
                _ => {}
            }
        }
        text.split_whitespace().collect::<Vec<_>>().join(" ")
    }

    /// Everything the section says itself is Korean; only what the server
    /// composed (titles, reasons, link labels, premise states) stays English.
    #[test]
    fn the_korean_section_has_no_english_outside_server_content() {
        let mut decision = item("a", AttentionCategoryWire::DissentAndPremises, 1_000_000);
        decision.premise = Some(AttentionPremiseWire {
            state: "If premise".into(),
            previous_state: Some("Fact".into()),
            condition: Some("C2-x".into()),
        });
        decision.conditions = Some(String::new());
        let mut shown = list(
            None,
            settings(
                NotificationDeliveryWire::Immediate,
                NotificationDeliveryWire::DailySummary,
            ),
            vec![
                decision.clone(),
                item("b", AttentionCategoryWire::ExpertRequests, 2_000_000),
            ],
        );
        shown.summaries = vec![AttentionSummaryWire {
            category: AttentionCategoryWire::ExpertRequests,
            day: "2026-11-12".into(),
            count: 2,
        }];
        let html = render(
            KoreanSection,
            KoreanSectionProps {
                home: true,
                list: Some(shown),
                failed: false,
            },
        );
        let text = text_of(&html);
        for korean in [
            "내게 필요한 행동",
            "알림: 전문가 요청 — 즉시 · 나에게 영향을 주는 변경 — 하루에 한 번 · 반대 의견과 조건부 전제 — 항상 즉시",
            "내 사안 어디에서든 공유 설정에서 바꿀 수 있습니다.",
            "2026-11-12 UTC 일일 요약 — 전문가 요청: 그날의 항목 2개가 아직 내 행동을 기다립니다.",
            "중요 · 반대 의견과 조건부 전제",
            "이유: Reason a.",
            "영향: Impact a.",
            "필요한 행동: Action a.",
            "전제: If premise (이전: Fact) · 조건: C2-x",
            "조건: 없음",
            "읽지 않음",
            "읽음으로 표시",
            "모두 읽음으로 표시",
        ] {
            assert!(text.contains(korean), "{korean} missing: {text}");
        }
        let mut residue = text;
        for server in [
            TITLE,
            "Reason a.",
            "Reason b.",
            "Impact a.",
            "Impact b.",
            "Action a.",
            "Action b.",
            "Open the request",
            "2026-11-12",
            "If premise",
            "Fact",
            "C2-x",
            "UTC",
        ] {
            residue = residue.replace(server, " ");
        }
        residue = residue.replace(&crate::workbench::utc(1_000_000), " ");
        residue = residue.replace(&crate::workbench::utc(2_000_000), " ");
        assert!(
            !residue.chars().any(|c| c.is_ascii_alphabetic()),
            "English text outside server content: {residue}"
        );

        // The failed and loading states.
        let failed = render(
            KoreanSection,
            KoreanSectionProps {
                home: true,
                list: None,
                failed: true,
            },
        );
        let text = text_of(&failed);
        assert!(text.contains("행동 항목을 불러오지 못했습니다."), "{text}");
        assert!(text.contains("행동 항목 다시 불러오기"), "{text}");
        let loading = render(
            KoreanSection,
            KoreanSectionProps {
                home: true,
                list: None,
                failed: false,
            },
        );
        assert!(text_of(&loading).contains("행동 항목을 불러오는 중…"));
    }
}
