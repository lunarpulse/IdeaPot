// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;
use crate::form::Submission;
use crate::settings_forms::{
    sharing_key, SettingsEdit, SettingsField, SettingsForms, SharingCtx, NOTIFICATIONS_BASE,
    TOPIC_BASE, WORKSPACE_BASE,
};

fn topic() -> Uuid {
    Uuid::from_u128(7)
}

fn en(msg: Msg) -> String {
    Text::english().get(msg).into_owned()
}

fn lost() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

fn policy(
    workspace: Option<&str>,
    topic: Option<&str>,
    effective: Option<(&str, &str)>,
    can_edit: bool,
) -> SharingPolicyWire {
    SharingPolicyWire {
        workspace_default: workspace.map(str::to_owned),
        topic_default: topic.map(str::to_owned),
        effective_default: effective.map(|(audience, _)| audience.to_owned()),
        source: effective.map(|(_, source)| source.to_owned()),
        can_edit,
    }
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

/// The rows as the screen says them in English.
fn rows_en(rows: Vec<PanelRow>) -> Vec<(String, String)> {
    rows.into_iter()
        .map(|row| (en(row.label), en(row.value)))
        .collect()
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

/// What a test hands the harness's frame state back through.
#[derive(Clone, Copy)]
struct Probe {
    forms: Signal<Option<SettingsForms>>,
}

#[derive(Clone, PartialEq)]
struct AreaProps {
    policy: Option<SharingPolicyWire>,
    notifications: Option<NotificationSettingsWire>,
    failed: bool,
    /// The topic default's save was sent and its answer lost.
    unconfirmed: bool,
    /// The notification settings' save was sent and its answer lost.
    notifications_unconfirmed: bool,
    text: Text,
}

impl Default for AreaProps {
    fn default() -> Self {
        Self {
            policy: None,
            notifications: None,
            failed: false,
            unconfirmed: false,
            notifications_unconfirmed: false,
            text: Text::english(),
        }
    }
}

#[component]
fn AreaHarness(props: AreaProps) -> Element {
    use_context_provider(|| props.text.locale());
    let data = crate::form::tests::fixtures::topic_data(vec![]);
    let state = crate::test_support::provide_frame_settings(
        &data,
        props.policy.clone(),
        props.notifications,
        props.failed,
    );
    let forms = state.settings_forms;
    let probe = try_use_context::<Probe>();
    let unconfirmed = props.unconfirmed;
    let notifications_unconfirmed = props.notifications_unconfirmed;
    let current = props.notifications;
    let read = props.policy.clone();
    use_hook(move || {
        if let Some(probe) = probe {
            let mut handed = probe.forms;
            handed.set(Some(forms));
        }
        if unconfirmed {
            let slot = forms.sharing.slot(sharing_key(SharingScopeKey::Topic));
            let (mut model, mut on_demand) = (slot.model, slot.on_demand);
            on_demand.write().opened();
            let mut model = model.write();
            model.pin(&SharingCtx::of(SharingScopeKey::Topic, read.as_ref()));
            model.edit(SettingsEdit::Audience("Only me".into()));
            let Submission::Send(_) = model.submit(topic()) else {
                panic!("the save is sent");
            };
            let generation = model.generation;
            model.settle(generation, Err(lost()));
        }
        if notifications_unconfirmed {
            let slot = forms.notifications.slot(Uuid::nil());
            let (mut model, mut on_demand) = (slot.model, slot.on_demand);
            on_demand.write().opened();
            let mut model = model.write();
            model.pin(&current);
            model.edit(SettingsEdit::Delivery(
                SettingsField::ExpertRequests,
                NotificationDeliveryWire::DailySummary,
            ));
            let Submission::Send(_) = model.submit(topic()) else {
                panic!("the save is sent");
            };
            let generation = model.generation;
            model.settle(generation, Err(lost()));
        }
    });
    rsx! { SettingsArea { topic_id: topic().to_string() } }
}

fn area_dom(props: AreaProps) -> (VirtualDom, Probe) {
    let mut dom = VirtualDom::new_with_props(AreaHarness, props);
    let probe = dom.in_scope(ScopeId::ROOT, || {
        let probe = Probe {
            forms: Signal::new(None),
        };
        provide_context(probe);
        probe
    });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    for _ in 0..4 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    (dom, probe)
}

fn render_area(props: AreaProps) -> String {
    let (dom, _) = area_dom(props);
    dioxus_ssr::render(&dom)
}

/// The settings screen with both reads, in `text`'s locale (for the locale
/// tests): a member who can edit, the topic's default overriding the
/// workspace's.
pub(crate) fn render_screen_in(text: Text) -> String {
    render_area(AreaProps {
        policy: Some(policy(
            Some("Only me"),
            Some("Topic members"),
            Some(("Topic members", "Topic default")),
            true,
        )),
        notifications: Some(settings(
            NotificationDeliveryWire::Immediate,
            NotificationDeliveryWire::DailySummary,
        )),
        text,
        ..AreaProps::default()
    })
}

#[test]
fn the_sharing_panel_names_who_can_change_the_default_its_source_and_no_past_change() {
    let t = Text::english();
    let past = "Changing defaults does not change existing materials, stances, shares, or AI conversations. AI conversations, summaries, and session insights still start private and require explicit sharing.";
    let row = |label: &str, value: &str| (label.to_owned(), value.to_owned());
    // No policy: no default applies, nothing is set.
    assert_eq!(
        rows_en(sharing_rows(t, &policy(None, None, None, false))),
        vec![
            row(
                "Who can change them",
                "Only designated sharing administrators can change defaults."
            ),
            row("Default", &en(Msg::DefaultNone)),
            row("Workspace default", "Not set"),
            row("Topic default", "Not set"),
            row("Past content", past),
        ]
    );
    // The workspace's alone applies.
    assert_eq!(
        rows_en(sharing_rows(
            t,
            &policy(
                Some("Only me"),
                None,
                Some(("Only me", "Workspace default")),
                false
            )
        )),
        vec![
            row(
                "Who can change them",
                "Only designated sharing administrators can change defaults."
            ),
            row("Default", "Only me (Workspace default)"),
            row("Workspace default", "Only me"),
            row("Topic default", "Not set"),
            row("Past content", past),
        ]
    );
    // The topic's overrides it; an administrator is told how designation
    // works.
    assert_eq!(
        rows_en(sharing_rows(
            t,
            &policy(
                Some("Only me"),
                Some("Topic members"),
                Some(("Topic members", "Topic default")),
                true
            )
        )),
        vec![
            row(
                "Who can change them",
                "You can edit sharing defaults. Administrator designation is managed only through the CLI."
            ),
            row("Default", "Topic members (Topic default)"),
            row("Workspace default", "Only me"),
            row("Topic default", "Topic members"),
            row("Past content", past),
        ]
    );
    // On screen: the panel first, its rows, its note, no roster.
    let html = render_screen_in(Text::english());
    assert_in_order(
        &html,
        &[
            "id=\"settings\"",
            "data-area=\"settings\"",
            "data-component=\"settings\"",
            ">Settings</h2>",
            "id=\"settings-sharing\"",
            "tabindex=\"-1\"",
            ">Sharing defaults</h3>",
            "Who can change them",
            "Topic members (Topic default)",
            "Past content",
            "Workspace means this entire deployment: one shared default, not separate workspaces or tenants. Topic defaults override the workspace default.",
            "id=\"notification-settings\"",
        ],
    );
    assert!(!html.contains("Designate administrator"), "{html}");
}

#[test]
fn a_member_who_cannot_edit_has_no_control_to_change_defaults() {
    let member = render_area(AreaProps {
        policy: Some(policy(
            Some("Only me"),
            None,
            Some(("Only me", "Workspace default")),
            false,
        )),
        ..AreaProps::default()
    });
    for base in ["settings-workspace-default", "settings-topic-default"] {
        assert!(!member.contains(base), "{base}: {member}");
    }
    assert!(!member.contains("Change the workspace default"), "{member}");
    assert!(!member.contains("Change the topic default"), "{member}");
    assert!(!member.contains("<select"), "{member}");
    // The panel says why.
    assert!(
        member.contains("Only designated sharing administrators can change defaults."),
        "{member}"
    );
    // Positive control: an administrator has both, each opened on demand.
    let admin = render_area(AreaProps {
        policy: Some(policy(
            Some("Only me"),
            None,
            Some(("Only me", "Workspace default")),
            true,
        )),
        ..AreaProps::default()
    });
    for (base, opener) in [
        ("settings-workspace-default", "Change the workspace default"),
        ("settings-topic-default", "Change the topic default"),
    ] {
        assert!(admin.contains(&format!("id=\"{base}-toggle\"")), "{admin}");
        assert!(admin.contains(opener), "{admin}");
        assert!(
            admin.contains(&format!("id=\"{base}-form-element\"")),
            "{admin}"
        );
    }
    assert_eq!(admin.matches("<select").count(), 2, "{admin}");
    // The untouched drafts are the read's values.
    assert!(
        admin.contains("<option value=\"Only me\" selected"),
        "{admin}"
    );
}

#[test]
fn an_unconfirmed_default_stays_after_editing_rights_are_withdrawn() {
    // The save's answer was lost; the read again says the member can no
    // longer change defaults.
    let (mut dom, probe) = area_dom(AreaProps {
        policy: Some(policy(None, None, None, false)),
        unconfirmed: true,
        ..AreaProps::default()
    });
    let html = dioxus_ssr::render(&dom);
    let opener = html
        .find("id=\"settings-topic-default-toggle\"")
        .map(|at| {
            &html[html[..at].rfind('<').unwrap_or(at)..at + html[at..].find('>').unwrap_or(0)]
        })
        .unwrap_or_else(|| panic!("the opener stays: {html}"));
    assert!(opener.contains("aria-expanded=\"true\""), "{opener}");
    assert!(html.contains(&en(Msg::FormUnknown)), "{html}");
    assert!(
        html.contains("<option value=\"Only me\" selected"),
        "the input stays: {html}"
    );
    // Only the unconfirmed form stays; the other is not offered.
    assert!(!html.contains("settings-workspace-default"), "{html}");
    // The same submit sends the retained request, byte for byte.
    let forms = dom
        .in_runtime(|| *probe.forms.peek())
        .expect("the frame's forms");
    dom.in_runtime(|| {
        let mut model = forms
            .sharing
            .slot(sharing_key(SharingScopeKey::Topic))
            .model;
        let retained = model.peek().retry.request.clone().expect("retained");
        let Submission::Send(again) = model.write().submit(topic()) else {
            panic!("the same submit is sent");
        };
        assert_eq!(*again, retained);
    });
    dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    // Confirmed while the member still cannot change defaults: the opener
    // goes, the success sentence (role=status) is announced and the
    // landing owner stays mounted.
    let key = sharing_key(SharingScopeKey::Topic);
    dom.in_scope(ScopeId::ROOT, || {
        let slot = forms.sharing.slot(key);
        let generation = slot.model.peek().generation;
        let request = slot.model.peek().retry.request.clone().expect("sent");
        forms
            .sharing
            .answered(key, generation, TOPIC_BASE, &request, Ok(()));
    });
    for _ in 0..4 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    let html = dioxus_ssr::render(&dom);
    assert!(!html.contains("settings-topic-default-toggle"), "{html}");
    assert!(
        html.contains("id=\"settings-topic-default-outcome\""),
        "{html}"
    );
    assert!(html.contains(&en(Msg::SharingDefaultSaved)), "{html}");
}

#[test]
fn every_id_on_the_settings_screen_is_unique_with_all_three_forms_open() {
    let read = policy(None, None, None, true);
    // Each sharing default refused before sending (nothing chosen), then
    // the topic default and the notification settings unconfirmed.
    for unconfirmed in [false, true] {
        let (mut dom, probe) = area_dom(AreaProps {
            policy: Some(read.clone()),
            notifications: Some(settings(
                NotificationDeliveryWire::Immediate,
                NotificationDeliveryWire::DailySummary,
            )),
            unconfirmed,
            notifications_unconfirmed: unconfirmed,
            ..AreaProps::default()
        });
        let forms = dom
            .in_runtime(|| *probe.forms.peek())
            .expect("the frame's forms");
        dom.in_runtime(|| {
            let workspace = forms.sharing.slot(sharing_key(SharingScopeKey::Workspace));
            let topic_slot = forms.sharing.slot(sharing_key(SharingScopeKey::Topic));
            let notifications = forms.notifications.slot(Uuid::nil());
            for on_demand in [
                workspace.on_demand,
                topic_slot.on_demand,
                notifications.on_demand,
            ] {
                let mut on_demand = on_demand;
                let mut state = on_demand.write();
                state.open = true;
                state.recorded = true;
            }
            let mut refused = vec![(workspace, SharingScopeKey::Workspace)];
            if !unconfirmed {
                refused.push((topic_slot, SharingScopeKey::Topic));
            }
            for (slot, scope) in refused {
                let mut model = slot.model;
                let mut model = model.write();
                model.pin(&SharingCtx::of(scope, Some(&read)));
                assert!(matches!(model.submit(topic()), Submission::Invalid(_)));
            }
        });
        for _ in 0..4 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
        let html = dioxus_ssr::render(&dom);
        // Positive controls: each form is drawn with its success sentence,
        // its fields and its status line where it has one.
        for base in [WORKSPACE_BASE, TOPIC_BASE, NOTIFICATIONS_BASE] {
            for suffix in ["outcome", "form", "form-element", "submit"] {
                assert!(
                    html.contains(&format!("id=\"{base}-{suffix}\"")),
                    "{base}-{suffix}: {html}"
                );
            }
        }
        for id in [
            format!("{WORKSPACE_BASE}-status"),
            format!("{TOPIC_BASE}-status"),
            SettingsField::Audience.id(WORKSPACE_BASE),
            SettingsField::Audience.id(TOPIC_BASE),
            SettingsField::ExpertRequests.id(NOTIFICATIONS_BASE),
        ] {
            assert!(html.contains(&format!("id=\"{id}\"")), "{id}: {html}");
        }
        assert_eq!(
            html.matches(&en(Msg::FormUnknown)).count(),
            if unconfirmed { 2 } else { 0 },
            "{html}"
        );
        assert_eq!(
            crate::test_support::repeated_ids(&html),
            Vec::<String>::new(),
            "{html}"
        );
    }
}

#[test]
fn the_notification_panel_offers_both_categories_and_a_fixed_dissent_line() {
    assert_eq!(
        rows_en(notification_rows(&settings(
            NotificationDeliveryWire::Immediate,
            NotificationDeliveryWire::DailySummary,
        ))),
        vec![
            ("Expert requests".to_owned(), "Immediately".to_owned()),
            (
                "Changes that affect you".to_owned(),
                "Once a day, as a one-line summary".to_owned()
            ),
            (
                "Dissent and conditional premises".to_owned(),
                "Always shown immediately; this cannot be turned off.".to_owned()
            ),
        ]
    );
    let html = render_screen_in(Text::english());
    assert_in_order(
        &html,
        &[
            "id=\"notification-settings\"",
            "tabindex=\"-1\"",
            "id=\"notification-settings-heading\"",
            ">Your notifications</h3>",
            "Expert requests",
            "Immediately",
            "Changes that affect you",
            "Once a day, as a one-line summary",
            "Dissent and conditional premises",
            "Always shown immediately; this cannot be turned off.",
            "id=\"settings-notifications-toggle\"",
            "Change your notification settings",
        ],
    );
}

/// The person's notification panel in a frame whose settings read gave
/// `current` (or failed).
#[component]
fn SettingsHarness(current: Option<NotificationSettingsWire>, failed: bool) -> Element {
    let data = crate::form::tests::fixtures::topic_data(vec![]);
    crate::test_support::provide_frame_settings(&data, None, current, failed);
    rsx! { NotificationsPanel { topic_id: topic(), reload_generation: 0 } }
}

fn render_settings(current: Option<NotificationSettingsWire>, failed: bool) -> String {
    let mut dom =
        VirtualDom::new_with_props(SettingsHarness, SettingsHarnessProps { current, failed });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    for _ in 0..4 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    dioxus_ssr::render(&dom)
}

#[test]
fn settings_section_offers_both_categories_and_a_fixed_dissent_line() {
    let html = render_settings(
        Some(settings(
            NotificationDeliveryWire::DailySummary,
            NotificationDeliveryWire::Immediate,
        )),
        false,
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
    // Two categories (the form's own fieldset aside), two radios each.
    assert_eq!(html.matches("class=\"choice-group\"").count(), 2, "{html}");
    assert_eq!(html.matches("type=\"radio\"").count(), 4, "{html}");
    for absent in ["<article", "role=\"status\"", "role=\"alert\""] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }

    let failed = render_settings(None, true);
    assert!(failed.contains("Your notifications"), "{failed}");
    assert!(!failed.contains("<form"), "{failed}");
    assert!(failed.contains("role=\"alert\""), "{failed}");
    assert!(
        failed.contains("Notification settings could not be read."),
        "{failed}"
    );
}

/// The notification panel after a successful read of `Immediate` twice;
/// with `failed`, a read again then failed; with `edited`, the member
/// opened the form and changed expert requests to a daily summary
/// without saving.
#[component]
fn StaleNotificationsHarness(failed: bool, edited: bool) -> Element {
    let data = crate::form::tests::fixtures::topic_data(vec![]);
    let current = Some(settings(
        NotificationDeliveryWire::Immediate,
        NotificationDeliveryWire::Immediate,
    ));
    let state = crate::test_support::provide_frame_artifacts(
        &data,
        crate::test_support::FrameReads {
            notifications: current,
            notifications_failed: failed,
            ..crate::test_support::FrameReads::default()
        },
    );
    let forms = state.settings_forms;
    use_hook(move || {
        if edited {
            let slot = forms.notifications.slot(Uuid::nil());
            let (mut model, mut on_demand) = (slot.model, slot.on_demand);
            on_demand.write().opened();
            let mut model = model.write();
            model.pin(&current);
            model.edit(SettingsEdit::Delivery(
                SettingsField::ExpertRequests,
                NotificationDeliveryWire::DailySummary,
            ));
        }
    });
    rsx! { NotificationsPanel { topic_id: topic(), reload_generation: 0 } }
}

fn render_stale_notifications(failed: bool, edited: bool) -> String {
    let mut dom = VirtualDom::new_with_props(
        StaleNotificationsHarness,
        StaleNotificationsHarnessProps { failed, edited },
    );
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    for _ in 0..4 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    dioxus_ssr::render(&dom)
}

/// Whether each expert request radio is checked, in order (immediately,
/// then a daily summary).
fn expert_radios(html: &str) -> Vec<bool> {
    let name = format!(
        "name=\"{}\"",
        SettingsField::ExpertRequests.id(NOTIFICATIONS_BASE)
    );
    html.split("<input")
        .skip(1)
        .map(|input| &input[..input.find('>').unwrap_or(input.len())])
        .filter(|input| input.contains(&name))
        .map(|input| input.contains("checked"))
        .collect()
}

#[test]
fn a_failed_notification_read_again_keeps_the_last_rows_and_an_edited_form() {
    let stale = render_stale_notifications(true, true);
    // The last successful read's rows stay, said to be that read's.
    assert_in_order(
        &stale,
        &[
            "id=\"notification-settings-heading\"",
            &en(Msg::DissentValue),
            &en(Msg::NotificationsStale),
        ],
    );
    assert!(
        !stale.contains(&en(Msg::NotificationsLoadFailed)),
        "{stale}"
    );
    // The edited form stays open with the member's choice.
    let form = form_region(&stale, NOTIFICATIONS_BASE);
    assert!(form.contains(&en(Msg::SaveNotificationSettings)), "{form}");
    assert_eq!(expert_radios(form), vec![false, true], "{form}");
    // Positive control: a current read says nothing of the kind.
    let current = render_stale_notifications(false, true);
    assert!(
        current.contains(&en(Msg::DissentValue)) && !current.contains(&en(Msg::NotificationsStale)),
        "{current}"
    );
    assert_eq!(
        expert_radios(form_region(&current, NOTIFICATIONS_BASE)),
        vec![false, true]
    );
    // A first read that failed has no rows to keep: it could not be read.
    let failed = render_settings(None, true);
    assert!(
        failed.contains(&en(Msg::NotificationsLoadFailed))
            && !failed.contains(&en(Msg::DissentValue))
            && !failed.contains(&en(Msg::NotificationsStale)),
        "{failed}"
    );
}

#[test]
fn the_settings_screen_waits_for_its_first_read_and_offers_read_again() {
    let loading = render_area(AreaProps::default());
    assert!(loading.contains("Loading settings…"), "{loading}");
    assert!(!loading.contains("id=\"settings-sharing\""), "{loading}");
    let failed = render_area(AreaProps {
        failed: true,
        ..AreaProps::default()
    });
    assert!(failed.contains("Settings could not be loaded."), "{failed}");
    assert!(
        failed.contains("id=\"settings-read-again-first\""),
        "{failed}"
    );
    assert!(failed.contains(">Read again<"), "{failed}");
    assert!(!failed.contains("id=\"settings-sharing\""), "{failed}");
    // Waiting or failed, the screen keeps its own level-two heading and adds
    // no level-one heading of its own.
    for html in [&loading, &failed] {
        assert!(!html.contains("<h1"), "{html}");
        assert!(
            html.contains("<h2 id=\"settings-heading\"") && html.contains(">Settings</h2>"),
            "{html}"
        );
    }
    // Positive control: a read shows the panels and neither line.
    let read = render_screen_in(Text::english());
    assert!(read.contains("id=\"settings-sharing\""), "{read}");
    assert!(!read.contains("Loading settings…") && !read.contains("could not be loaded"));
}

#[test]
fn a_failed_read_again_says_the_values_are_the_last_read() {
    let props = AreaProps {
        policy: Some(policy(
            None,
            Some("Only me"),
            Some(("Only me", "Topic default")),
            false,
        )),
        notifications: Some(settings(
            NotificationDeliveryWire::Immediate,
            NotificationDeliveryWire::Immediate,
        )),
        ..AreaProps::default()
    };
    let stale = render_area(AreaProps {
        failed: true,
        ..props.clone()
    });
    assert_in_order(
        &stale,
        &[
            "Settings could not be read again; the values shown are from the last read.",
            "id=\"settings-sharing\"",
            "Only me (Topic default)",
        ],
    );
    // Positive control: a current read says nothing of the kind.
    let current = render_area(props);
    assert!(!current.contains("could not be read again"), "{current}");
    assert!(current.contains("Only me (Topic default)"), "{current}");
}

/// The block of the retained requests, if drawn.
fn retained_block(html: &str) -> Option<&str> {
    let at = html.find("<section id=\"settings-retained\"")?;
    let rest = &html[at..];
    Some(&rest[..rest.find("</section>").map_or(rest.len(), |end| end + 10)])
}

/// The settings form `base`, from its region to the end of its form.
fn form_region<'a>(html: &'a str, base: &str) -> &'a str {
    let at = html
        .find(&format!("id=\"{base}-form\""))
        .unwrap_or_else(|| panic!("{base}: {html}"));
    let rest = &html[at..];
    &rest[..rest.find("</form>").map_or(rest.len(), |end| end + 7)]
}

/// The retained request of form `slot` is sent again, byte for byte.
fn assert_resends<S: crate::form::FormSpec>(dom: &VirtualDom, slot: crate::form::FormSlot<S>)
where
    S::Request: serde::Serialize,
{
    dom.in_runtime(|| {
        let mut model = slot.model;
        let retained = model.peek().retry.request.clone().expect("retained");
        let Submission::Send(again) = model.write().submit(topic()) else {
            panic!("the same submit is sent");
        };
        assert_eq!(
            serde_json::to_string(&*again).expect("bytes"),
            serde_json::to_string(&retained).expect("bytes")
        );
    });
}

#[test]
fn without_the_policy_read_an_unconfirmed_default_stays_confirmable_apart() {
    for failed in [true, false] {
        let (dom, probe) = area_dom(AreaProps {
            failed,
            unconfirmed: true,
            ..AreaProps::default()
        });
        let html = dioxus_ssr::render(&dom);
        let waiting = if failed {
            "Settings could not be loaded."
        } else {
            "Loading settings…"
        };
        assert_in_order(
            &html,
            &[
                waiting,
                "<section id=\"settings-retained\"",
                "aria-labelledby=\"settings-retained-heading\"",
                &en(Msg::RetainedRequestsHeading),
                &en(Msg::RetainedRequestsHelp),
            ],
        );
        let block = retained_block(&html).expect("the retained block");
        let form = form_region(block, TOPIC_BASE);
        assert!(form.contains(&en(Msg::FormUnknown)), "{form}");
        assert!(form.contains(&en(Msg::SaveTopicDefault)), "{form}");
        assert!(
            form.contains("<option value=\"Only me\" selected"),
            "the input stays: {form}"
        );
        // No value of a read is drawn, and the other form is not offered.
        for absent in [
            "id=\"settings-sharing\"",
            "id=\"notification-settings\"",
            "settings-workspace-default",
            &en(Msg::WhoCanChange),
            &en(Msg::PastContentValue),
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
        assert!(!crate::test_support::has_uuid(block), "{block}");
        let forms = dom
            .in_runtime(|| *probe.forms.peek())
            .expect("the frame's forms");
        let slot = dom.in_runtime(|| forms.sharing.slot(sharing_key(SharingScopeKey::Topic)));
        assert_resends(&dom, slot);
    }
    // Positive control: nothing unconfirmed, no block.
    let html = render_area(AreaProps {
        failed: true,
        ..AreaProps::default()
    });
    assert_eq!(retained_block(&html), None, "{html}");
}

#[test]
fn without_the_notification_read_an_unconfirmed_save_stays_confirmable() {
    // The notification read failed beside a sharing policy read: the form
    // stays in its panel with no row of a read.
    let (dom, probe) = area_dom(AreaProps {
        policy: Some(policy(None, None, None, false)),
        failed: true,
        notifications_unconfirmed: true,
        ..AreaProps::default()
    });
    let html = dioxus_ssr::render(&dom);
    assert_in_order(
        &html,
        &[
            "id=\"notification-settings\"",
            &en(Msg::NotificationsLoadFailed),
            "id=\"settings-notifications-form\"",
        ],
    );
    let form = form_region(&html, NOTIFICATIONS_BASE);
    assert!(form.contains(&en(Msg::FormUnknown)), "{form}");
    assert!(form.contains(&en(Msg::SaveNotificationSettings)), "{form}");
    assert!(!html.contains(&en(Msg::DissentValue)), "no row: {html}");
    assert_eq!(retained_block(&html), None, "{html}");
    let forms = dom
        .in_runtime(|| *probe.forms.peek())
        .expect("the frame's forms");
    let slot = dom.in_runtime(|| forms.notifications.slot(Uuid::nil()));
    assert_resends(&dom, slot);
    // Neither read: the save is drawn apart.
    let (dom, probe) = area_dom(AreaProps {
        failed: true,
        notifications_unconfirmed: true,
        ..AreaProps::default()
    });
    let html = dioxus_ssr::render(&dom);
    let block = retained_block(&html).unwrap_or_else(|| panic!("the retained block: {html}"));
    let form = form_region(block, NOTIFICATIONS_BASE);
    assert!(form.contains(&en(Msg::FormUnknown)), "{form}");
    assert!(form.contains(&en(Msg::SaveNotificationSettings)), "{form}");
    for absent in [
        "id=\"notification-settings\"",
        &en(Msg::DissentValue),
        &en(Msg::NotificationsLoadFailed),
    ] {
        assert!(!html.contains(absent), "{absent}: {html}");
    }
    let forms = dom
        .in_runtime(|| *probe.forms.peek())
        .expect("the frame's forms");
    let slot = dom.in_runtime(|| forms.notifications.slot(Uuid::nil()));
    assert_resends(&dom, slot);
}

/// The screen without its reads and with an unconfirmed topic default, in
/// `text`'s locale (for the locale tests).
pub(crate) fn render_retained_in(text: Text) -> String {
    render_area(AreaProps {
        failed: true,
        unconfirmed: true,
        text,
        ..AreaProps::default()
    })
}

/// What the frame's automation limit read holds for the panel: not started,
/// failed, or the deployment's value (a number or none).
#[derive(Clone, Copy, PartialEq)]
enum Seen {
    Unstarted,
    Failed,
    Read(Option<u32>),
}

#[component]
fn AutomationHarness(seen: Seen, text: Text) -> Element {
    use_context_provider(|| text.locale());
    let data = crate::form::tests::fixtures::topic_data(vec![]);
    crate::test_support::provide_frame_artifacts(
        &data,
        crate::test_support::FrameReads {
            automation_policy: match seen {
                Seen::Read(limit) => Some(ideapot_wire::AutomationLimitPolicyWire {
                    question_limit: limit,
                }),
                _ => None,
            },
            automation_policy_failed: seen == Seen::Failed,
            ..crate::test_support::FrameReads::default()
        },
    );
    rsx! { AutomationPolicyPanel {} }
}

fn render_automation(seen: Seen, text: Text) -> String {
    let mut dom =
        VirtualDom::new_with_props(AutomationHarness, AutomationHarnessProps { seen, text });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    for _ in 0..4 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    dioxus_ssr::render(&dom)
}

fn limit_read(limit: Option<u32>) -> Seen {
    Seen::Read(limit)
}

#[test]
fn the_automation_panel_shows_four_read_only_rows_with_the_deployment_value() {
    let html = render_automation(limit_read(Some(7)), Text::english());
    assert_in_order(
        &html,
        &[
            "id=\"settings-automation\"",
            "id=\"settings-automation-heading\"",
            ">Automation limit</h3>",
            "id=\"settings-automation-unit\"",
            "private AI session; every model call spends one of it.",
            "id=\"settings-automation-limit\"",
            "data-limit=\"set\"",
            "data-question-limit=\"7\"",
            "7 per session",
            "id=\"settings-automation-expert\"",
            "Included: a request to an expert spends one of the session",
            "id=\"settings-automation-resume\"",
            "nothing resumes by itself.",
            "This is read-only.",
        ],
    );
    // Read only: no form, no button, no input.
    for control in ["<form", "<button", "<input", "<select", "<textarea"] {
        assert!(!html.contains(control), "{control}: {html}");
    }
    // No other row carries the limit.
    assert_eq!(html.matches("data-question-limit").count(), 1, "{html}");
}

#[test]
fn an_unset_deployment_value_reads_not_set_and_has_no_number() {
    let html = render_automation(limit_read(None), Text::english());
    assert!(html.contains("data-limit=\"unset\""), "{html}");
    assert!(!html.contains("data-question-limit"), "{html}");
    assert!(
        html.contains("Not set: a private AI session cannot be opened."),
        "{html}"
    );
    // Positive control: a set value has the number and no such sentence.
    let set = render_automation(limit_read(Some(10)), Text::english());
    assert!(set.contains("data-question-limit=\"10\""), "{set}");
    assert!(!set.contains("Not set:"), "{set}");
}

#[test]
fn the_automation_panel_says_it_could_not_read_and_shows_no_value_before_a_read() {
    // Before the read starts nothing is said and no request is made.
    let loading = render_automation(Seen::Unstarted, Text::english());
    assert!(!loading.contains("could not be loaded"), "{loading}");
    let failed = render_automation(Seen::Failed, Text::english());
    assert!(
        failed.contains("id=\"settings-automation-failed\""),
        "{failed}"
    );
    assert!(
        failed.contains("The automation limit could not be loaded."),
        "{failed}"
    );
    for html in [&loading, &failed] {
        assert!(
            html.contains("id=\"settings-automation-heading\""),
            "{html}"
        );
        assert!(!html.contains("settings-automation-limit"), "{html}");
        assert!(!html.contains("data-limit"), "{html}");
    }
}

#[test]
fn the_screen_draws_the_automation_panel_between_sharing_and_notifications() {
    let html = render_screen_in(Text::english());
    assert_in_order(
        &html,
        &[
            "id=\"settings-sharing\"",
            "id=\"settings-automation\"",
            "id=\"notification-settings\"",
        ],
    );
    assert!(
        crate::test_support::repeated_ids(&html).is_empty(),
        "{:?}",
        crate::test_support::repeated_ids(&html)
    );
}

// ── The data-processing panel ──────────────────────────────────────────────

use ideapot_wire::{
    ApprovalCriteriaWire, DataProcessingApprovalWire, DataProcessingChangeKindWire,
    DataProcessingChangeLineWire, DataProcessingKeyWire, DataProcessingWire,
};

/// What the frame's data-processing read holds for the panel.
#[derive(Clone, PartialEq)]
enum DataSeen {
    Unstarted,
    Failed,
    /// A read, with a read again that failed after it.
    Stale(DataProcessingWire),
    Read(DataProcessingWire),
}

fn data_key(model: &str, withdrawn: bool, version: u64) -> DataProcessingKeyWire {
    DataProcessingKeyWire {
        approval: DataProcessingApprovalWire {
            provider: "openai".into(),
            purpose: "demo".into(),
            model_id: model.into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            criteria: ApprovalCriteriaWire {
                training_use_excluded: Some(true),
                abuse_log_retention_accepted: Some(true),
                abuse_log_note: Some("Legal holds only.".into()),
                subprocessors_reviewed_on: Some("2026-12-07".into()),
            },
        },
        version,
        withdrawn,
        approver_handle: Some("jimin".into()),
        approved_at_micros: Some(0),
        last_change: Some(DataProcessingChangeLineWire {
            kind: if withdrawn {
                DataProcessingChangeKindWire::Withdrawn
            } else {
                DataProcessingChangeKindWire::Replaced
            },
            by_handle: Some("jimin".into()),
            at_micros: 0,
        }),
    }
}

fn data_read(keys: Vec<DataProcessingKeyWire>, can_edit: bool) -> DataProcessingWire {
    DataProcessingWire { keys, can_edit }
}

#[component]
fn DataHarness(seen: DataSeen, text: Text) -> Element {
    use_context_provider(|| text.locale());
    let data = crate::form::tests::fixtures::topic_data(vec![]);
    let (read, failed) = match seen {
        DataSeen::Unstarted => (None, false),
        DataSeen::Failed => (None, true),
        DataSeen::Stale(read) => (Some(read), true),
        DataSeen::Read(read) => (Some(read), false),
    };
    crate::test_support::provide_frame_artifacts(
        &data,
        crate::test_support::FrameReads {
            data_processing: read,
            data_processing_failed: failed,
            ..crate::test_support::FrameReads::default()
        },
    );
    rsx! { crate::data_processing_forms::DataProcessingPanel { topic_id: topic() } }
}

fn render_data_in(seen: DataSeen, text: Text, mode: Option<crate::work_mode::WorkMode>) -> String {
    let mut dom = VirtualDom::new_with_props(DataHarness, DataHarnessProps { seen, text });
    crate::test_support::provide_frame_roots(&mut dom);
    if let Some(mode) = mode {
        crate::test_support::provide_mode_root(&mut dom, mode);
    }
    dom.rebuild_in_place();
    for _ in 0..4 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    dioxus_ssr::render(&dom)
}

fn render_data(seen: DataSeen, text: Text) -> String {
    render_data_in(seen, text, None)
}

#[test]
fn an_administrator_sees_each_approval_with_its_rows_and_the_controls_to_change_it() {
    let html = render_data(
        DataSeen::Read(data_read(vec![data_key("model-1", false, 2)], true)),
        Text::english(),
    );
    assert_in_order(
        &html,
        &[
            "id=\"settings-data-processing\"",
            "id=\"settings-data-processing-heading\"",
            ">Model data processing</h3>",
            "You can approve, replace and withdraw approvals.",
            "id=\"settings-data-processing-0\"",
            "Approval: openai, demo",
            "In force",
            "model-1",
            "Off: the provider keeps no stored responses",
            "Excluded: the provider does not train on these requests",
            "Legal holds only.",
            "List reviewed on 2026-12-07",
            "jimin",
            "Approval version 2",
            "Replaced by jimin on 1970-01-01 00:00:00 UTC",
            "Replace this approval",
            "Withdraw this approval",
        ],
    );
    assert!(html.contains("data-approval-state=\"in_force\""), "{html}");
    for id in [
        "settings-data-processing-0-edit-open",
        "settings-data-processing-0-edit-withdraw",
    ] {
        assert!(html.contains(&format!("id=\"{id}\"")), "{id}: {html}");
    }
    // The key of the deployment's provider is listed, so no second first
    // approval is offered.
    assert!(!html.contains("settings-data-processing-new"), "{html}");
    // No form until the editor is opened.
    assert!(!html.contains("<form"), "{html}");
    assert!(
        crate::test_support::repeated_ids(&html).is_empty(),
        "{:?}",
        crate::test_support::repeated_ids(&html)
    );
}

#[test]
fn a_member_who_cannot_change_approvals_sees_the_rows_and_no_control() {
    let html = render_data(
        DataSeen::Read(data_read(vec![data_key("model-1", false, 1)], false)),
        Text::english(),
    );
    assert!(
        html.contains(
            "Only sharing administrators who are members of this topic can change approvals."
        ),
        "{html}"
    );
    assert!(html.contains("model-1"), "{html}");
    for control in [
        "<button",
        "<form",
        "<input",
        "<textarea",
        "-open\"",
        "-withdraw\"",
    ] {
        assert!(!html.contains(control), "{control}: {html}");
    }
    // Nothing approved: the same, with the sentence that nothing is sent.
    let none = render_data(DataSeen::Read(data_read(vec![], false)), Text::english());
    assert!(
        none.contains("No model data processing is approved for this topic"),
        "{none}"
    );
    assert!(!none.contains("<button"), "{none}");
}

#[test]
fn an_administrator_can_make_the_first_approval_and_a_withdrawn_key_can_be_approved_again() {
    let none = render_data(DataSeen::Read(data_read(vec![], true)), Text::english());
    assert!(
        none.contains("id=\"settings-data-processing-none\""),
        "{none}"
    );
    assert!(
        none.contains("id=\"settings-data-processing-new-open\""),
        "{none}"
    );
    assert!(none.contains("Approve model data processing"), "{none}");
    assert!(!none.contains("Withdraw this approval"), "{none}");

    let withdrawn = render_data(
        DataSeen::Read(data_read(vec![data_key("model-1", true, 3)], true)),
        Text::english(),
    );
    assert!(
        withdrawn.contains("data-approval-state=\"withdrawn\""),
        "{withdrawn}"
    );
    assert!(
        withdrawn.contains("Withdrawn: nothing is sent for this approval"),
        "{withdrawn}"
    );
    assert!(
        withdrawn.contains("Withdrawn by jimin on 1970-01-01 00:00:00 UTC"),
        "{withdrawn}"
    );
    // Approving again is offered on the key itself; no withdrawal is.
    assert!(
        withdrawn.contains("id=\"settings-data-processing-0-edit-open\""),
        "{withdrawn}"
    );
    assert!(!withdrawn.contains("Withdraw this approval"), "{withdrawn}");
    assert!(
        !withdrawn.contains("settings-data-processing-new"),
        "{withdrawn}"
    );
}

#[test]
fn an_approval_made_without_criteria_says_no_criteria_are_recorded() {
    let mut key = data_key("model-1", false, 1);
    key.approval.criteria = ApprovalCriteriaWire::default();
    key.approver_handle = None;
    key.approved_at_micros = None;
    key.last_change = None;
    let html = render_data(DataSeen::Read(data_read(vec![key], false)), Text::english());
    assert!(html.contains("No criteria recorded"), "{html}");
    assert!(!html.contains("Training use"), "{html}");
    assert!(html.contains("An operator"), "{html}");
    assert!(
        html.contains("No change since this approval was carried over"),
        "{html}"
    );
}

#[test]
fn the_panel_says_when_the_approvals_could_not_be_read_or_may_be_out_of_date() {
    // Before the read starts nothing is said and no control is drawn.
    let unstarted = render_data(DataSeen::Unstarted, Text::english());
    assert!(!unstarted.contains("could not be loaded"), "{unstarted}");
    assert!(!unstarted.contains("<button"), "{unstarted}");
    let failed = render_data(DataSeen::Failed, Text::english());
    assert!(
        failed.contains("id=\"settings-data-processing-failed\""),
        "{failed}"
    );
    assert!(
        failed.contains("The model data-processing approvals could not be loaded."),
        "{failed}"
    );
    assert!(!failed.contains("<button"), "{failed}");
    // A read again that failed keeps the last rows and says they may be old.
    let stale = render_data(
        DataSeen::Stale(data_read(vec![data_key("model-1", false, 1)], true)),
        Text::english(),
    );
    assert!(
        stale.contains("id=\"settings-data-processing-stale\""),
        "{stale}"
    );
    assert!(stale.contains("may be out of date"), "{stale}");
    assert!(stale.contains("model-1"), "{stale}");
}

#[test]
fn the_simple_view_shows_the_approvals_and_draws_no_write_control() {
    let html = render_data_in(
        DataSeen::Read(data_read(vec![data_key("model-1", false, 2)], true)),
        Text::english(),
        Some(crate::work_mode::WorkMode::Simple),
    );
    assert!(html.contains("model-1"), "{html}");
    assert!(html.contains("Approval version 2"), "{html}");
    for control in [
        "<button",
        "<form",
        "<input",
        "<textarea",
        "-open\"",
        "-withdraw\"",
    ] {
        assert!(!html.contains(control), "{control}: {html}");
    }
    let none = render_data_in(
        DataSeen::Read(data_read(vec![], true)),
        Text::english(),
        Some(crate::work_mode::WorkMode::Simple),
    );
    assert!(!none.contains("<button"), "{none}");
}

/// The data-processing panel of an administrator with one approval in force at
/// version 2, drawn in `text` (the locale test file reads it in Korean).
pub(crate) fn render_data_panel_in(text: Text) -> String {
    render_data(
        DataSeen::Read(data_read(vec![data_key("model-1", false, 2)], true)),
        text,
    )
}

#[test]
fn the_screen_draws_the_data_processing_panel_between_automation_and_notifications() {
    let html = render_screen_in(Text::english());
    assert_in_order(
        &html,
        &[
            "id=\"settings-automation\"",
            "id=\"settings-data-processing\"",
            "id=\"notification-settings\"",
        ],
    );
    assert!(
        crate::test_support::repeated_ids(&html).is_empty(),
        "{:?}",
        crate::test_support::repeated_ids(&html)
    );
}

// ── The connector scopes section ───────────────────────────────────────────

use ideapot_wire::connector::{ConnectorScopeWire, ConnectorScopesWire};

/// What the frame's connector scopes read holds for the section.
#[derive(Clone, PartialEq)]
enum ScopesSeen {
    Unstarted,
    Failed,
    /// A read again that failed after an applied read.
    Stale(ConnectorScopesWire),
    Read(ConnectorScopesWire),
}

fn scope(source: &str, boundary: &str, allowed: &str) -> ConnectorScopeWire {
    ConnectorScopeWire {
        source: source.into(),
        boundary: boundary.into(),
        allowed: allowed.into(),
    }
}

#[component]
fn ScopesHarness(seen: ScopesSeen, text: Text) -> Element {
    use_context_provider(|| text.locale());
    let data = crate::form::tests::fixtures::topic_data(vec![]);
    let (connector_scopes, connector_scopes_failed) = match seen {
        ScopesSeen::Unstarted => (None, false),
        ScopesSeen::Failed => (None, true),
        ScopesSeen::Stale(read) => (Some(read), true),
        ScopesSeen::Read(read) => (Some(read), false),
    };
    crate::test_support::provide_frame_artifacts(
        &data,
        crate::test_support::FrameReads {
            connector_scopes,
            connector_scopes_failed,
            ..crate::test_support::FrameReads::default()
        },
    );
    rsx! { ConnectorScopesPanel {} }
}

fn render_scopes(seen: ScopesSeen, text: Text) -> String {
    let mut dom = VirtualDom::new_with_props(ScopesHarness, ScopesHarnessProps { seen, text });
    crate::test_support::provide_frame_roots(&mut dom);
    dom.rebuild_in_place();
    for _ in 0..4 {
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
    }
    dioxus_ssr::render(&dom)
}

const SCOPES_NOTE: &str = "Connector scopes are granted and revoked only through the CLI by a sharing administrator. A scope never widens what the connection itself can reach.";

#[test]
fn the_connector_scopes_section_lists_each_active_scope_in_a_labelled_section() {
    let html = render_scopes(
        ScopesSeen::Read(ConnectorScopesWire {
            scopes: vec![
                scope(
                    "Team docs",
                    "Connection-internal document",
                    "http://connector-fake:8090/docs/scoped/",
                ),
                scope("Public pages", "Public web", "https://example.org/"),
            ],
        }),
        Text::english(),
    );
    assert_in_order(
        &html,
        &[
            "<section id=\"settings-connector-scopes\"",
            "aria-labelledby=\"connector-scopes-heading\"",
            "<h3 id=\"connector-scopes-heading\"",
            ">Connector scopes</h3>",
            "<ul id=\"settings-connector-scopes-list\"",
            "<li>Team docs — Connection-internal document: http://connector-fake:8090/docs/scoped/</li>",
            "<li>Public pages — Public web: https://example.org/</li>",
            SCOPES_NOTE,
        ],
    );
    assert_eq!(html.matches("<li").count(), 2, "{html}");
    assert!(!html.contains("No connector scopes are allowed"), "{html}");
    assert!(!html.contains("could not be loaded"), "{html}");
    // Read only: nothing on the section changes a scope.
    assert!(
        !html.contains("<button") && !html.contains("<input"),
        "{html}"
    );
}

#[test]
fn a_topic_without_scopes_says_none_is_allowed_and_a_failed_read_is_never_an_empty_list() {
    let empty = render_scopes(
        ScopesSeen::Read(ConnectorScopesWire { scopes: vec![] }),
        Text::english(),
    );
    assert!(
        empty.contains("No connector scopes are allowed for this topic."),
        "{empty}"
    );
    assert!(empty.contains(SCOPES_NOTE), "{empty}");
    assert!(
        !empty.contains("<ul") && !empty.contains("could not be loaded"),
        "{empty}"
    );

    for failed in [
        ScopesSeen::Failed,
        // The earlier read is not shown beside the failure: the scope may
        // have been revoked since.
        ScopesSeen::Stale(ConnectorScopesWire {
            scopes: vec![scope("Team docs", "Public web", "https://example.org/")],
        }),
    ] {
        let html = render_scopes(failed, Text::english());
        assert!(
            html.contains("id=\"settings-connector-scopes-failed\"")
                && html.contains("Connector scopes could not be loaded."),
            "{html}"
        );
        assert!(!html.contains("No connector scopes are allowed"), "{html}");
        assert!(
            !html.contains("<li") && !html.contains("example.org"),
            "{html}"
        );
    }

    let loading = render_scopes(ScopesSeen::Unstarted, Text::english());
    assert!(loading.contains("Loading connector scopes…"), "{loading}");
    assert!(
        !loading.contains("No connector scopes are allowed"),
        "{loading}"
    );
}

#[test]
fn the_screen_draws_the_connector_scopes_after_sharing_and_before_automation() {
    let html = render_screen_in(Text::english());
    assert_in_order(
        &html,
        &[
            "id=\"settings-sharing\"",
            "id=\"settings-connector-scopes\"",
            "id=\"settings-automation\"",
        ],
    );
    assert!(
        crate::test_support::repeated_ids(&html).is_empty(),
        "{:?}",
        crate::test_support::repeated_ids(&html)
    );
}
