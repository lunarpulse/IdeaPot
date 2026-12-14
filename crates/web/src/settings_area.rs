// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The settings screen (S-12) in the topic frame
//! (`/topics/:topic_id/sharing-settings`, the workspace group's `Settings`
//! in the navigation). It shows the frame's sharing policy read and the
//! person's notification settings read as two permission-panels: who can
//! change the sharing defaults, the default that applies and where it comes
//! from, the workspace's and the topic's values and that past content does
//! not change; and how the two configurable categories of notifications are
//! delivered beside the line no setting changes. Each panel opens its forms
//! on demand; a member who cannot change the sharing defaults gets no
//! control to change them (the panel's first row says who can).
//!
//! Workspace means this whole deployment: one shared default, not a tenant.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::connector::ConnectorScopesWire;
use ideapot_wire::{NotificationDeliveryWire, NotificationSettingsWire, SharingPolicyWire};

use crate::automation_policy::policy_rows;
use crate::context_header::TopicContext;
use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::data_processing_forms::DataProcessingPanel;
use crate::form::SharingScopeKey;
use crate::i18n::{use_text, Msg, Text};
use crate::material_forms::{audience_label, source_label};
use crate::permission_panel::{PanelRow, PermissionPanel};
use crate::settings_forms::{sharing_key, NotificationsDisclosure, SharingDefaultDisclosure};
use crate::topic_frame::{use_hydrated, SharingPolicySnapshot, TopicFrameState};

// ── The rows ───────────────────────────────────────────────────────────────

/// The value row of one scope's default: its audience, or not set.
fn scope_value(value: Option<&str>) -> Msg {
    value.map_or(Msg::NotSet, audience_label)
}

/// The sharing panel's rows: who can change the defaults, the default that
/// applies with its source, the workspace's and the topic's values, and
/// that past content does not change.
pub(crate) fn sharing_rows(t: Text, policy: &SharingPolicyWire) -> Vec<PanelRow> {
    let who = if policy.can_edit {
        Msg::CanEditDefaults
    } else {
        Msg::OnlyAdminsCanEdit
    };
    let applied = match (&policy.effective_default, &policy.source) {
        (Some(audience), Some(source)) => Msg::DefaultWithSource {
            audience: t.get(audience_label(audience)).into_owned(),
            source: t.get(source_label(source)).into_owned(),
        },
        _ => Msg::DefaultNone,
    };
    vec![
        PanelRow::new(Msg::WhoCanChange, who),
        PanelRow::new(Msg::PermissionDefault, applied),
        PanelRow::new(
            Msg::WorkspaceDefaultRow,
            scope_value(policy.workspace_default.as_deref()),
        ),
        PanelRow::new(
            Msg::TopicDefaultRow,
            scope_value(policy.topic_default.as_deref()),
        ),
        PanelRow::new(Msg::PastContentRow, Msg::PastContentValue),
    ]
}

/// How a category of notifications is delivered, as its row says it.
fn delivery_row(delivery: NotificationDeliveryWire) -> Msg {
    match delivery {
        NotificationDeliveryWire::Immediate => Msg::AttentionDeliveryImmediate,
        NotificationDeliveryWire::DailySummary => Msg::DeliveryDailyLong,
    }
}

/// The notification panel's rows: the two configurable categories and the
/// one no setting changes.
pub(crate) fn notification_rows(settings: &NotificationSettingsWire) -> Vec<PanelRow> {
    vec![
        PanelRow::new(
            Msg::ExpertRequestsRow,
            delivery_row(settings.expert_requests),
        ),
        PanelRow::new(
            Msg::ChangesAffectingMeRow,
            delivery_row(settings.changes_affecting_me),
        ),
        PanelRow::new(Msg::DissentRow, Msg::DissentValue),
    ]
}

// ── The screen ─────────────────────────────────────────────────────────────

/// The settings screen of the frame's topic. Its mount starts the frame's
/// sharing policy and notification settings reads the first time
/// (`settings_active`), which then live with the frame.
#[component]
pub(crate) fn SettingsArea(topic_id: String) -> Element {
    let t = use_text();
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    let mut active = state.settings_active;
    let mut automation_active = state.automation_active;
    use_effect(move || {
        if !*active.peek() {
            active.set(true);
        }
        if !*automation_active.peek() {
            automation_active.set(true);
        }
    });
    // A document load or a router move to an address with a fragment (the
    // attention list's link to the notification settings).
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let snapshot = state.sharing_policy.snapshot();
    let failed = state.sharing_policy.failed();
    let topic = Uuid::parse_str(&topic_id).unwrap_or_default();
    let unread = snapshot.is_none();
    rsx! {
        section {
            id: "settings",
            class: "settings",
            "data-area": "settings",
            "data-component": "settings",
            "aria-labelledby": "settings-heading",
            "data-hydrated": "{hydrated}",
            h2 { id: "settings-heading", class: "type-heading", "{t.get(Msg::SettingsHeading)}" }
            p { id: "settings-scope", class: "type-body", "{t.get(Msg::SettingsScope)}" }
            if let Some(snapshot) = snapshot {
                SettingsBody { topic_id: topic, snapshot, stale: failed }
            } else if failed {
                div { class: "stack-tight",
                    FeedbackMessage {
                        id: "settings-failed",
                        tone: Tone::Error,
                        text: t.get(Msg::SettingsLoadFailed).into_owned(),
                    }
                    ActionControl {
                        id: "settings-read-again-first",
                        stays_in_simple: true,
                        label: t.get(Msg::ReadAgain).into_owned(),
                        kind: ActionKind::Secondary,
                        onclick: move |_| {
                            let mut read_again = context.read_again;
                            read_again += 1;
                        },
                    }
                }
            } else {
                p { role: "status", class: "type-meta", "{t.get(Msg::SettingsLoading)}" }
            }
            if unread {
                RetainedSettingsForms { topic_id: topic }
            }
        }
    }
}

/// The screen of one applied sharing policy read: a read again that failed
/// says the values are the last read's, then the sharing panel and the
/// notification panel.
#[component]
fn SettingsBody(topic_id: Uuid, snapshot: Rc<SharingPolicySnapshot>, stale: bool) -> Element {
    let t = use_text();
    let policy = snapshot.data.clone();
    let reload_generation = snapshot.reload;
    rsx! {
        div { class: "settings__body",
            if stale {
                FeedbackMessage {
                    id: "settings-stale",
                    tone: Tone::Warning,
                    text: t.get(Msg::SettingsStale).into_owned(),
                }
            }
            SharingPanel { topic_id, policy, reload_generation }
            ConnectorScopesPanel {}
            AutomationPolicyPanel {}
            DataProcessingPanel { topic_id }
            NotificationsPanel { topic_id, reload_generation }
        }
    }
}

/// The sharing defaults: the panel, then the two forms (a designated
/// sharing administrator's, or one whose save is unconfirmed).
#[component]
pub(crate) fn SharingPanel(
    topic_id: Uuid,
    policy: Rc<SharingPolicyWire>,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    rsx! {
        PermissionPanel {
            id: "settings-sharing",
            heading: Msg::SharingDefaultsHeading,
            rows: sharing_rows(t, &policy),
            note: Some(Msg::ScopeNote),
            focusable: true,
            SharingDefaultDisclosure {
                topic_id,
                scope: SharingScopeKey::Workspace,
                policy: Some(policy.clone()),
                reload_generation,
            }
            SharingDefaultDisclosure {
                topic_id,
                scope: SharingScopeKey::Topic,
                policy: Some(policy.clone()),
                reload_generation,
            }
        }
    }
}

/// What the connector scopes section says for the frame's read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ScopesView {
    /// The read failed: said as a failure, never drawn as an empty list.
    Failed,
    /// The read has not answered yet.
    Loading,
    /// The read answered with no active scope.
    Empty,
    /// One line per active scope, in the order the read gave them.
    List(Vec<(String, String, String)>),
}

/// The view of a connector scopes read: a failed latest read hides whatever
/// an earlier one held, so a scope that may have been revoked since is not
/// shown as allowed.
pub(crate) fn scopes_view(failed: bool, read: Option<&ConnectorScopesWire>) -> ScopesView {
    match (failed, read) {
        (true, _) => ScopesView::Failed,
        (false, None) => ScopesView::Loading,
        (false, Some(read)) if read.scopes.is_empty() => ScopesView::Empty,
        (false, Some(read)) => ScopesView::List(
            read.scopes
                .iter()
                .map(|scope| {
                    (
                        scope.source.clone(),
                        scope.boundary.clone(),
                        scope.allowed.clone(),
                    )
                })
                .collect(),
        ),
    }
}

/// The connector scopes a sharing administrator allowed for this topic, read
/// only: one line per active scope, or that none is allowed, or that the
/// read failed. It names no way to change them on the screen: they are
/// granted and revoked only through the CLI.
#[component]
fn ConnectorScopesPanel() -> Element {
    let t = use_text();
    let read = use_context::<TopicFrameState>().connector_scopes;
    let snapshot = read.snapshot();
    let view = scopes_view(
        read.failed(),
        snapshot.as_ref().map(|snapshot| &*snapshot.data),
    );
    rsx! {
        section {
            id: "settings-connector-scopes",
            class: "section stack",
            "aria-labelledby": "connector-scopes-heading",
            h3 { id: "connector-scopes-heading", class: "type-label", "{t.get(Msg::ConnectorScopesHeading)}" }
            match view {
                ScopesView::Failed => rsx! {
                    FeedbackMessage {
                        id: "settings-connector-scopes-failed",
                        tone: Tone::Error,
                        text: t.get(Msg::ConnectorScopesFailed).into_owned(),
                    }
                },
                ScopesView::Loading => rsx! {
                    p { role: "status", class: "type-meta", "{t.get(Msg::ConnectorScopesLoading)}" }
                },
                ScopesView::Empty => rsx! {
                    p { id: "settings-connector-scopes-empty", class: "type-body", "{t.get(Msg::ConnectorScopesEmpty)}" }
                },
                ScopesView::List(scopes) => rsx! {
                    ul { id: "settings-connector-scopes-list", class: "item-list",
                        for (index , (source , boundary , allowed)) in scopes.into_iter().enumerate() {
                            li { key: "{index}", {t.get(Msg::ConnectorScopeLine { source, boundary, allowed }).into_owned()} }
                        }
                    }
                },
            }
            p { class: "type-meta", "{t.get(Msg::ConnectorScopesNote)}" }
        }
    }
}

/// The automation limit panel: what the limit applies to, its value (or
/// that none is set), that a request to an expert is included and who
/// resumes a session, read only. It takes the frame's policy read: still
/// being read, or failed, it says so instead of rows; a read again that
/// failed keeps the last read's rows.
#[component]
fn AutomationPolicyPanel() -> Element {
    let t = use_text();
    let read = use_context::<TopicFrameState>().automation_policy;
    let policy = read.policy();
    let status = read.status();
    let rows = policy.as_ref().map(policy_rows).unwrap_or_default();
    rsx! {
        PermissionPanel {
            id: "settings-automation",
            heading: Msg::AutomationHeading,
            rows,
            note: Some(Msg::AutomationNote),
            focusable: true,
            if policy.is_none() {
                if status.failed {
                    FeedbackMessage {
                        id: "settings-automation-failed",
                        tone: Tone::Error,
                        text: t.get(Msg::AutomationLoadFailed).into_owned(),
                    }
                } else if status.updating {
                    p { role: "status", class: "type-meta", "{t.get(Msg::AutomationLoading)}" }
                }
            }
        }
    }
}

/// The person's notifications: the panel (or why it cannot be read) and
/// the form that changes them. A read again that failed keeps the last
/// successful read's rows and says they are that read's.
#[component]
pub(crate) fn NotificationsPanel(topic_id: Uuid, reload_generation: u64) -> Element {
    let t = use_text();
    let notifications = use_context::<TopicFrameState>().notifications;
    let read = notifications.settings();
    let failed = notifications.failed();
    rsx! {
        PermissionPanel {
            id: "notification-settings",
            heading: Msg::NotificationsHeading,
            rows: read.as_ref().map(notification_rows).unwrap_or_default(),
            note: Some(Msg::NotificationsNote),
            focusable: true,
            if read.is_none() {
                if failed {
                    FeedbackMessage {
                        id: "notification-settings-failed",
                        tone: Tone::Error,
                        text: t.get(Msg::NotificationsLoadFailed).into_owned(),
                    }
                } else {
                    p { role: "status", class: "type-meta", "{t.get(Msg::SettingsLoading)}" }
                }
            } else if failed {
                FeedbackMessage {
                    id: "notification-settings-stale",
                    tone: Tone::Warning,
                    text: t.get(Msg::NotificationsStale).into_owned(),
                }
            }
            NotificationsDisclosure { topic_id, read, reload_generation }
        }
    }
}

/// The forms whose save is in flight or unconfirmed on a screen without the
/// sharing policy read: absence is no confirmation, so each keeps its
/// status line and the same submit sends the retained request; no value of
/// a read is drawn beside them.
#[component]
fn RetainedSettingsForms(topic_id: Uuid) -> Element {
    let t = use_text();
    let state = use_context::<TopicFrameState>();
    let forms = state.settings_forms;
    let sharing: Vec<(Uuid, SharingScopeKey, u64)> = forms
        .sharing
        .unsettled()
        .into_iter()
        .filter_map(|(key, slot)| {
            let scope = [SharingScopeKey::Workspace, SharingScopeKey::Topic]
                .into_iter()
                .find(|scope| sharing_key(*scope) == key)?;
            let generation = slot.model.peek().applied_reload.unwrap_or_default();
            Some((key, scope, generation))
        })
        .collect();
    let notifications = forms
        .notifications
        .unsettled()
        .first()
        .map(|(_, slot)| slot.model.peek().applied_reload.unwrap_or_default());
    if sharing.is_empty() && notifications.is_none() {
        return rsx! {};
    }
    let read = state.notifications.settings();
    rsx! {
        section { id: "settings-retained", class: "section stack", "aria-labelledby": "settings-retained-heading",
            h3 { id: "settings-retained-heading", class: "type-heading", "{t.get(Msg::RetainedRequestsHeading)}" }
            p { id: "settings-retained-help", "{t.get(Msg::RetainedRequestsHelp)}" }
            for (key, scope, reload_generation) in sharing {
                SharingDefaultDisclosure { key: "{key}", topic_id, scope, policy: None, reload_generation, retained: true }
            }
            if let Some(reload_generation) = notifications {
                NotificationsDisclosure { topic_id, read, reload_generation, retained: true }
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests;
