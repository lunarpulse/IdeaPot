// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The forms of the settings screen (S-12) on the shared form behaviour: the
//! workspace's and the topic's sharing default (a designated sharing
//! administrator's) and the person's own notification settings. A missing
//! audience is told before anything is sent, with the server's sentence; a
//! refusal because the member is no designated administrator says so in
//! the catalog's words. The drafts, problems, status lines, retained
//! requests and open forms are the topic frame's ([`SettingsForms`]): they
//! outlive a move between the topic's screens, the frame sends the requests
//! and sees an explicit read again, and a coded refusal of the topic clears
//! them all.
//!
//! An untouched draft is what the read says. Only sending the same input
//! again confirms an unknown outcome, and a sharing default stays offered
//! while its outcome is unconfirmed, even once the read says the member can
//! no longer change defaults.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{
    NotificationDeliveryWire, NotificationSettingsWire, SetNotificationSettingsWire,
    SetSharingDefaultWire, SharingPolicyWire,
};

use crate::attention::set_notification_settings;
use crate::command::Command;
use crate::controls::{ChoiceGroup, RadioOption, SelectControl};
use crate::form::{
    action_offered, number_key, use_form, use_form_store, FormDisclosure, FormDisclosureView,
    FormRequest, FormShell, FormSpec, FormStatus, FormStore, Issue, Issues, Landing, LandingReads,
    OnDemand, SharingScopeKey,
};
use crate::i18n::{use_text, Msg, Text};
use crate::sharing_policy::set_sharing_default;
use crate::topic_frame::{PanelRead, SharingPolicySnapshot, TopicFrameState};
use crate::workbench::server_field_name;

// ── The server's words ─────────────────────────────────────────────────────

/// What the sharing policy service answers a member who is no designated
/// sharing administrator, and a save whose policy changed meanwhile.
const POLICY_DENIED: &str = "denied";
const POLICY_CONFLICT: &str = "conflict";

/// The id bases of the three forms.
pub(crate) const WORKSPACE_BASE: &str = "settings-workspace-default";
pub(crate) const TOPIC_BASE: &str = "settings-topic-default";
pub(crate) const NOTIFICATIONS_BASE: &str = "settings-notifications";

/// The delivery tokens the notification radios send.
const IMMEDIATE: &str = "immediate";
const DAILY_SUMMARY: &str = "daily_summary";

/// The id base of the sharing default form of `scope`.
pub(crate) fn sharing_base(scope: SharingScopeKey) -> &'static str {
    match scope {
        SharingScopeKey::Workspace => WORKSPACE_BASE,
        SharingScopeKey::Topic => TOPIC_BASE,
    }
}

/// The form-state key of the sharing default form of `scope`.
pub(crate) fn sharing_key(scope: SharingScopeKey) -> Uuid {
    match scope {
        SharingScopeKey::Workspace => number_key(0),
        SharingScopeKey::Topic => number_key(1),
    }
}

fn audience_field(scope: SharingScopeKey) -> &'static str {
    match scope {
        SharingScopeKey::Workspace => crate::machine_text::SHARING_POLICY_WORKSPACE_AUDIENCE_FIELD,
        SharingScopeKey::Topic => crate::machine_text::SHARING_POLICY_TOPIC_AUDIENCE_FIELD,
    }
}

fn scope_of(token: &str) -> SharingScopeKey {
    if token == SharingScopeKey::Workspace.token() {
        SharingScopeKey::Workspace
    } else {
        SharingScopeKey::Topic
    }
}

/// The status line a form draws: a denial is said in the catalog's words.
pub(crate) fn shown_status(status: Option<FormStatus>) -> Option<FormStatus> {
    match status {
        Some(FormStatus::Rejected(text)) if text == POLICY_DENIED => {
            Some(FormStatus::Refused(Msg::SharingDenied))
        }
        other => other,
    }
}

/// A save's failure as the shared form behaviour reads it: the policy
/// service's conflict is the shared conflict (an explicit read again
/// discards the draft); every other failure is as the server sent it.
pub(crate) fn policy_failure(error: ServerFnError) -> ServerFnError {
    match &error {
        ServerFnError::ServerError { message, .. } if message == POLICY_CONFLICT => {
            ServerFnError::new(crate::machine_text::CONFLICT)
        }
        _ => error,
    }
}

// ── The fields and edits ───────────────────────────────────────────────────

/// Every field of the three forms, in the order they are drawn.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum SettingsField {
    Audience,
    ExpertRequests,
    ChangesAffectingMe,
}

impl SettingsField {
    pub(crate) fn id(self, base: &str) -> String {
        match self {
            SettingsField::Audience => format!("{base}-audience"),
            SettingsField::ExpertRequests => format!("{base}-expert-requests"),
            SettingsField::ChangesAffectingMe => format!("{base}-changes-affecting-me"),
        }
    }
}

/// An edit of a settings form: the audience chosen, or how a category of
/// notifications is delivered.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum SettingsEdit {
    Audience(String),
    Delivery(SettingsField, NotificationDeliveryWire),
}

// ── A sharing default ──────────────────────────────────────────────────────

/// What a sharing default form reads: its scope and that scope's value.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SharingCtx {
    pub(crate) scope: SharingScopeKey,
    pub(crate) current: Option<String>,
}

impl SharingCtx {
    pub(crate) fn of(scope: SharingScopeKey, policy: Option<&SharingPolicyWire>) -> Self {
        Self {
            scope,
            current: policy.and_then(|policy| scope.value(policy).map(str::to_owned)),
        }
    }
}

/// A sharing default as chosen: the scope it sets and the audience.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct SharingDefaultDraft {
    pub(crate) scope: SharingScopeKey,
    pub(crate) audience: String,
}

impl Default for SharingDefaultDraft {
    fn default() -> Self {
        Self {
            scope: SharingScopeKey::Topic,
            audience: String::new(),
        }
    }
}

/// The workspace's or the topic's sharing default. An untouched draft is
/// the read's value of its scope.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct SharingDefaultSpec;

impl FormSpec for SharingDefaultSpec {
    type Draft = SharingDefaultDraft;
    type Field = SettingsField;
    type Edit = SettingsEdit;
    type Ctx = SharingCtx;
    type Request = SetSharingDefaultWire;
    const FOLLOWS_READ: bool = true;

    fn initial(ctx: &SharingCtx) -> SharingDefaultDraft {
        SharingDefaultDraft {
            scope: ctx.scope,
            audience: ctx.current.clone().unwrap_or_default(),
        }
    }

    fn apply(draft: &mut SharingDefaultDraft, edit: SettingsEdit) -> SettingsField {
        if let SettingsEdit::Audience(audience) = edit {
            draft.audience = audience;
        }
        SettingsField::Audience
    }

    fn validate(draft: &SharingDefaultDraft) -> Issues<SettingsField> {
        let chosen = [
            crate::machine_text::AUDIENCE_ONLY_ME,
            crate::machine_text::AUDIENCE_TOPIC_MEMBERS,
        ]
        .contains(&draft.audience.as_str());
        Issues::new(if chosen {
            Vec::new()
        } else {
            vec![Issue {
                field: SettingsField::Audience,
                message: Msg::ChooseSharingAudience,
            }]
        })
    }

    fn revalidates(_: SettingsField) -> bool {
        false
    }

    fn request(topic_id: Uuid, draft: &SharingDefaultDraft) -> SetSharingDefaultWire {
        SetSharingDefaultWire {
            command_id: Uuid::nil(),
            topic_id,
            scope: draft.scope.token().to_owned(),
            audience: draft.audience.clone(),
        }
    }

    fn field_id(field: SettingsField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(message: &str) -> Option<SettingsField> {
        server_field_name(message, |field| {
            field == crate::machine_text::SHARING_POLICY_WORKSPACE_AUDIENCE_FIELD
                || field == crate::machine_text::SHARING_POLICY_TOPIC_AUDIENCE_FIELD
        })
        .map(|_| SettingsField::Audience)
    }

    fn server_field_in(draft: &SharingDefaultDraft, message: &str) -> Option<SettingsField> {
        server_field_name(message, |field| field == audience_field(draft.scope))
            .map(|_| SettingsField::Audience)
    }

    fn forgets_refused() -> bool {
        true
    }
}

// ── The person's notifications ─────────────────────────────────────────────

/// How the two configurable categories are delivered, as chosen. Its default
/// is never drawn or sent: an untouched draft is the read's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct NotificationDraft {
    pub(crate) expert_requests: NotificationDeliveryWire,
    pub(crate) changes_affecting_me: NotificationDeliveryWire,
}

impl Default for NotificationDraft {
    fn default() -> Self {
        Self {
            expert_requests: NotificationDeliveryWire::Immediate,
            changes_affecting_me: NotificationDeliveryWire::Immediate,
        }
    }
}

impl From<NotificationSettingsWire> for NotificationDraft {
    fn from(settings: NotificationSettingsWire) -> Self {
        Self {
            expert_requests: settings.expert_requests,
            changes_affecting_me: settings.changes_affecting_me,
        }
    }
}

/// The person's own notification settings. An untouched draft is the read.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct NotificationSpec;

impl FormSpec for NotificationSpec {
    type Draft = NotificationDraft;
    type Field = SettingsField;
    type Edit = SettingsEdit;
    type Ctx = Option<NotificationSettingsWire>;
    type Request = SetNotificationSettingsWire;
    const FOLLOWS_READ: bool = true;

    fn initial(read: &Option<NotificationSettingsWire>) -> NotificationDraft {
        read.map(NotificationDraft::from).unwrap_or_default()
    }

    fn apply(draft: &mut NotificationDraft, edit: SettingsEdit) -> SettingsField {
        match edit {
            SettingsEdit::Delivery(SettingsField::ChangesAffectingMe, delivery) => {
                draft.changes_affecting_me = delivery;
                SettingsField::ChangesAffectingMe
            }
            SettingsEdit::Delivery(_, delivery) => {
                draft.expert_requests = delivery;
                SettingsField::ExpertRequests
            }
            SettingsEdit::Audience(_) => SettingsField::ExpertRequests,
        }
    }

    fn validate(_: &NotificationDraft) -> Issues<SettingsField> {
        Issues::none()
    }

    fn revalidates(_: SettingsField) -> bool {
        false
    }

    fn request(_: Uuid, draft: &NotificationDraft) -> SetNotificationSettingsWire {
        SetNotificationSettingsWire {
            command_id: Uuid::nil(),
            expert_requests: draft.expert_requests,
            changes_affecting_me: draft.changes_affecting_me,
        }
    }

    fn field_id(field: SettingsField, base: &str) -> String {
        field.id(base)
    }

    fn server_field(_: &str) -> Option<SettingsField> {
        None
    }

    fn forgets_refused() -> bool {
        true
    }
}

// ── The requests ───────────────────────────────────────────────────────────

impl Command for SetSharingDefaultWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl Command for SetNotificationSettingsWire {
    fn command_id(&self) -> Uuid {
        self.command_id
    }
    fn with_command_id(self, command_id: Uuid) -> Self {
        Self { command_id, ..self }
    }
}

impl FormRequest for SetSharingDefaultWire {
    type Receipt = ();

    async fn send(self) -> Result<(), ServerFnError> {
        set_sharing_default(self).await.map_err(policy_failure)
    }

    /// The sharing panel, once the policy read holds the saved value.
    fn landing(&self, _: &()) -> Option<Landing> {
        Some(Landing::SettingsSharing {
            scope: scope_of(&self.scope),
            audience: self.audience.clone(),
        })
    }
}

impl FormRequest for SetNotificationSettingsWire {
    type Receipt = NotificationSettingsWire;

    async fn send(self) -> Result<NotificationSettingsWire, ServerFnError> {
        set_notification_settings(self).await
    }

    /// The notification panel, once the settings read holds what was saved.
    fn landing(&self, saved: &NotificationSettingsWire) -> Option<Landing> {
        Some(Landing::SettingsNotifications {
            expert_requests: saved.expert_requests,
            changes_affecting_me: saved.changes_affecting_me,
        })
    }
}

// ── The frame's stores ─────────────────────────────────────────────────────

/// The frame's states of the S-12 forms (see [`crate::form::FormStore`]):
/// the two sharing defaults by their scope's key ([`sharing_key`]) and the
/// notification settings by the nil key.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct SettingsForms {
    pub(crate) sharing: FormStore<SharingDefaultSpec>,
    pub(crate) notifications: FormStore<NotificationSpec>,
}

/// The stores of the S-12 forms, created once per topic by the topic frame;
/// a confirmed save reads the sharing policy and the notification settings
/// again (`settings_revision`).
pub(crate) fn use_settings_forms(settings_revision: Signal<u64>) -> SettingsForms {
    SettingsForms {
        sharing: use_form_store(settings_revision),
        notifications: use_form_store(settings_revision),
    }
}

impl SettingsForms {
    /// An explicit read again of the settings, seen by the frame whether or
    /// not the settings screen shows the forms.
    pub(crate) fn observe_reload(self, generation: u64) {
        self.sharing.observe_reload(generation);
        self.notifications.observe_reload(generation);
    }

    /// What a coded refusal of the topic does: nothing protected stays.
    pub(crate) fn reset(self) {
        self.sharing.reset();
        self.notifications.reset();
    }
}

/// The frame's watch on the sharing policy read: each explicit read again
/// it applies reaches the forms (the notification settings are read again
/// by the same read again), whichever screen is shown.
pub(crate) fn use_settings_reload(forms: SettingsForms, policy: PanelRead<SharingPolicySnapshot>) {
    let reload = policy.snapshot().map(|snapshot| snapshot.reload);
    use_effect(use_reactive!(|reload| {
        if let Some(generation) = reload {
            forms.observe_reload(generation);
        }
    }));
}

/// The landing reads of a settings form: the sharing policy and the
/// notification settings reads it lands in.
pub(crate) fn settings_reads(
    policy: Option<Rc<SharingPolicyWire>>,
    notifications: Option<NotificationSettingsWire>,
) -> LandingReads {
    LandingReads {
        workbench: None,
        understanding: None,
        agreement: None,
        session: None,
        sent: None,
        incoming: None,
        concepts: None,
        impact: None,
        executions: None,
        artifacts: None,
        handoff: None,
        client_relay: None,
        sharing_policy: policy,
        notifications,
    }
}

// ── The forms as drawn ─────────────────────────────────────────────────────

fn error_of(t: Text, issues: &Issues<SettingsField>, field: SettingsField) -> Option<String> {
    issues
        .message_of(field)
        .map(|message| t.get(message.clone()).into_owned())
}

/// A sharing default as drawn: the audience of its scope.
#[component]
pub(crate) fn SharingDefaultView(
    base: String,
    scope: SharingScopeKey,
    draft: SharingDefaultDraft,
    issues: Issues<SettingsField>,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<SettingsEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    let (name, label, submit) = match scope {
        SharingScopeKey::Workspace => (
            Msg::WorkspaceDefaultFormName,
            Msg::WorkspaceAudienceField,
            Msg::SaveWorkspaceDefault,
        ),
        SharingScopeKey::Topic => (
            Msg::TopicDefaultFormName,
            Msg::TopicAudienceField,
            Msg::SaveTopicDefault,
        ),
    };
    {
        let machine_audience_only_me = crate::machine_text::AUDIENCE_ONLY_ME;
        let machine_audience_topic_members = crate::machine_text::AUDIENCE_TOPIC_MEMBERS;
        rsx! {
            FormShell {
                base: base.clone(),
                name: t.get(name).into_owned(),
                submit: t.get(submit).into_owned(),
                working: t.get(Msg::SettingsSaving).into_owned(),
                busy,
                status: shown_status(status),
                onsubmit,
                SelectControl {
                    id: SettingsField::Audience.id(&base),
                    label: t.get(label).into_owned(),
                    options: vec![
                        (machine_audience_only_me.to_owned(), t.get(Msg::AudienceOnlyMe).into_owned()),
                        (machine_audience_topic_members.to_owned(), t.get(Msg::AudienceTopicMembers).into_owned()),
                    ],
                    value: draft.audience.clone(),
                    placeholder: t.get(Msg::FormChooseExplicitly).into_owned(),
                    error: error_of(t, &issues, SettingsField::Audience),
                    onchange: move |event: FormEvent| onedit.call(SettingsEdit::Audience(event.value())),
                }
            }
        }
    }
}

/// The two radios of one category of notifications.
#[component]
fn DeliveryChoice(
    base: String,
    field: SettingsField,
    legend: Msg,
    value: NotificationDeliveryWire,
    onedit: EventHandler<SettingsEdit>,
) -> Element {
    let t = use_text();
    let id = field.id(&base);
    let choices = [
        (
            IMMEDIATE,
            NotificationDeliveryWire::Immediate,
            Msg::AttentionDeliveryImmediate,
        ),
        (
            DAILY_SUMMARY,
            NotificationDeliveryWire::DailySummary,
            Msg::DeliveryDailyLong,
        ),
    ];
    rsx! {
        ChoiceGroup { id: id.clone(), legend: t.get(legend).into_owned(),
            for (token, delivery, label) in choices {
                RadioOption {
                    key: "{token}",
                    id: "{id}-{token}",
                    name: id.clone(),
                    value: token,
                    label: t.get(label).into_owned(),
                    checked: value == delivery,
                    onchange: move |_| onedit.call(SettingsEdit::Delivery(field, delivery)),
                }
            }
        }
    }
}

/// The person's notification settings as drawn: the two categories, then
/// the line no setting changes before the submit.
#[component]
pub(crate) fn NotificationsView(
    base: String,
    draft: NotificationDraft,
    status: Option<FormStatus>,
    busy: bool,
    #[props(default)] onedit: EventHandler<SettingsEdit>,
    #[props(default)] onsubmit: EventHandler<()>,
) -> Element {
    let t = use_text();
    rsx! {
        FormShell {
            base: base.clone(),
            name: t.get(Msg::NotificationsFormName).into_owned(),
            submit: t.get(Msg::SaveNotificationSettings).into_owned(),
            working: t.get(Msg::SettingsSaving).into_owned(),
            busy,
            status,
            onsubmit,
            submit_note: t.get(Msg::NotificationsDissentLine).into_owned(),
            DeliveryChoice {
                base: base.clone(),
                field: SettingsField::ExpertRequests,
                legend: Msg::ExpertRequestsRow,
                value: draft.expert_requests,
                onedit,
            }
            DeliveryChoice {
                base: base.clone(),
                field: SettingsField::ChangesAffectingMe,
                legend: Msg::ChangesAffectingMeRow,
                value: draft.changes_affecting_me,
                onedit,
            }
        }
    }
}

// ── The forms on the frame's state ─────────────────────────────────────────

/// The opening button and region of a settings form: with `landing` (the
/// reads it lands in), [`FormDisclosure`] waits for the landing of a
/// confirmed save itself; without, the retained form of a screen without
/// its read is drawn as a [`FormDisclosureView`], and the landing is
/// waited for by the form drawn once the read shows the screen.
#[component]
fn SettingsDisclosure(
    base: String,
    label: Msg,
    outcome: Msg,
    offered: bool,
    on_demand: Signal<OnDemand>,
    landing: Option<LandingReads>,
    children: Element,
) -> Element {
    match landing {
        Some(data) => rsx! {
            FormDisclosure { base, label, outcome, offered, on_demand, data, {children} }
        },
        None => rsx! {
            FormDisclosureView { base, label, outcome, offered, on_demand, {children} }
        },
    }
}

/// "Change the workspace default" or "Change the topic default": offered
/// to a designated sharing administrator, and while a save of it is in
/// flight or unconfirmed whatever the read says; not offered, it stays
/// mounted for the success sentence and the landing of a confirmed save
/// (no opening button). `retained` draws it apart on a screen without the
/// sharing policy read (only while its save is unconfirmed).
#[component]
pub(crate) fn SharingDefaultDisclosure(
    topic_id: Uuid,
    scope: SharingScopeKey,
    policy: Option<Rc<SharingPolicyWire>>,
    reload_generation: u64,
    #[props(default)] retained: bool,
) -> Element {
    let forms = use_context::<TopicFrameState>().settings_forms;
    let base = sharing_base(scope);
    let form = use_form(
        forms.sharing,
        sharing_key(scope),
        topic_id,
        base.to_owned(),
        reload_generation,
    );
    let ctx = SharingCtx::of(scope, policy.as_deref());
    let can_edit = policy.as_deref().is_some_and(|policy| policy.can_edit);
    let offered = action_offered(can_edit, &form.slot.model.read());
    let (draft, issues, status, busy) = form.shown(&ctx);
    let on_demand = form.slot.on_demand;
    let label = match scope {
        SharingScopeKey::Workspace => Msg::WorkspaceDefaultOpen,
        SharingScopeKey::Topic => Msg::TopicDefaultOpen,
    };
    let (editing, submitting) = (form.clone(), form);
    let (edit_ctx, submit_ctx) = (ctx.clone(), ctx);
    rsx! {
        SettingsDisclosure {
            base: base.to_owned(),
            label,
            outcome: Msg::SharingDefaultSaved,
            offered,
            on_demand,
            landing: (!retained).then(|| settings_reads(policy, None)),
            SharingDefaultView {
                base: base.to_owned(),
                scope,
                draft,
                issues,
                status,
                busy,
                onedit: move |edit| editing.edit(&edit_ctx, edit),
                onsubmit: move |_| submitting.submit(&submit_ctx),
            }
        }
    }
}

/// "Change your notification settings": offered once the settings are
/// read, and while a save is in flight or unconfirmed whatever the read
/// says; not offered, it stays mounted for the success sentence and the
/// landing of a confirmed save (no opening button). `retained` draws it
/// apart on a screen without the sharing policy read (only while its save
/// is unconfirmed).
#[component]
pub(crate) fn NotificationsDisclosure(
    topic_id: Uuid,
    read: Option<NotificationSettingsWire>,
    reload_generation: u64,
    #[props(default)] retained: bool,
) -> Element {
    let forms = use_context::<TopicFrameState>().settings_forms;
    let form = use_form(
        forms.notifications,
        Uuid::nil(),
        topic_id,
        NOTIFICATIONS_BASE.to_owned(),
        reload_generation,
    );
    let offered = action_offered(read.is_some(), &form.slot.model.read());
    let (draft, _, status, busy) = form.shown(&read);
    let on_demand = form.slot.on_demand;
    let (editing, submitting) = (form.clone(), form);
    rsx! {
        SettingsDisclosure {
            base: NOTIFICATIONS_BASE.to_owned(),
            label: Msg::NotificationsOpen,
            outcome: Msg::NotificationsSaved,
            offered,
            on_demand,
            landing: (!retained).then(|| settings_reads(None, read)),
            NotificationsView {
                base: NOTIFICATIONS_BASE.to_owned(),
                draft,
                status,
                busy,
                onedit: move |edit| editing.edit(&read, edit),
                onsubmit: move |_| submitting.submit(&read),
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
pub(crate) mod tests;
