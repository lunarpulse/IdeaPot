// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
use super::*;
use crate::form::{FormModel, OnDemand, Submission};
use crate::i18n::Text;

fn topic() -> Uuid {
    Uuid::from_u128(7)
}

fn en(msg: Msg) -> String {
    Text::english().get(msg).into_owned()
}

fn lost() -> ServerFnError {
    ServerFnError::Request(dioxus::fullstack::RequestError::Request("offline".into()))
}

fn sent<F: std::fmt::Debug, R>(submission: Submission<F, R>) -> R {
    match submission {
        Submission::Send(request) => *request,
        Submission::Invalid(field) => panic!("nothing sent: {field:?}"),
        _ => panic!("nothing sent"),
    }
}

fn render<P: Clone + 'static, M: 'static>(
    root: impl dioxus::dioxus_core::ComponentFunction<P, M>,
    props: P,
) -> String {
    let mut dom = VirtualDom::new_with_props(root, props);
    dom.rebuild_in_place();
    dioxus_ssr::render(&dom)
}

/// Whether `message` is shown on the control with id `id` in `html`.
fn linked(html: &str, id: &str, message: &str) -> bool {
    let Some(at) = html.find(&format!("id=\"{id}\"")) else {
        return false;
    };
    let start = html[..at].rfind('<').unwrap_or(at);
    let control = &html[start..start + html[start..].find('>').unwrap_or(0)];
    control.contains("aria-invalid=\"true\"")
        && control.contains(&format!("{id}-error"))
        && html.contains(&format!("id=\"{id}-error\""))
        && html.contains(message)
}

fn topic_ctx(current: Option<&str>) -> SharingCtx {
    SharingCtx {
        scope: SharingScopeKey::Topic,
        current: current.map(str::to_owned),
    }
}

#[component]
fn SharingHarness(
    scope: SharingScopeKey,
    issues: Issues<SettingsField>,
    status: Option<FormStatus>,
) -> Element {
    rsx! {
        SharingDefaultView {
            base: sharing_base(scope),
            scope,
            draft: SharingDefaultDraft { scope, audience: String::new() },
            issues,
            status,
            busy: false,
        }
    }
}

/// The refusal of an audience that is no choice, on the form of `scope`.
fn audience_refusal(scope: SharingScopeKey) -> ideapot_wire::MessageCodeWire {
    ideapot_wire::MessageCodeWire::Choose {
        field: match scope {
            SharingScopeKey::Workspace => ideapot_wire::RefusalFieldWire::WorkspaceAudience,
            SharingScopeKey::Topic => ideapot_wire::RefusalFieldWire::TopicAudience,
        },
    }
}

/// Whether every S-12 form that ties the refusal of `code` to a field shows
/// it on that field's control, and at least one does.
pub(crate) fn server_code_is_linked(code: ideapot_wire::MessageCodeWire) -> bool {
    let refusal = crate::test_support::refusal(code);
    let message = crate::test_support::said(code);
    let mut any = false;
    for scope in [SharingScopeKey::Workspace, SharingScopeKey::Topic] {
        let draft = SharingDefaultDraft {
            scope,
            audience: String::new(),
        };
        if let Some(field) = SharingDefaultSpec::server_field_in(&draft, refusal) {
            any = true;
            let html = render(
                SharingHarness,
                SharingHarnessProps {
                    scope,
                    issues: Issues::new(vec![Issue {
                        field,
                        message: Msg::Refused(refusal),
                    }]),
                    status: Some(FormStatus::Rejected(refusal)),
                },
            );
            assert!(
                linked(&html, &field.id(sharing_base(scope)), &message),
                "{code:?} on {scope:?}: {html}"
            );
        }
    }
    any
}

#[test]
fn a_default_requires_an_explicit_audience() {
    let mut model = FormModel::<SharingDefaultSpec>::default();
    // Nothing set for the topic: the draft starts with nothing chosen.
    model.pin(&topic_ctx(None));
    assert_eq!(
        model.submit(topic()),
        Submission::Invalid(SettingsField::Audience)
    );
    assert_eq!(model.status, Some(FormStatus::Invalid(1)));
    assert_eq!(
        model
            .issues
            .clone()
            .into_vec()
            .into_iter()
            .map(|issue| (issue.field, en(issue.message)))
            .collect::<Vec<_>>(),
        vec![(
            SettingsField::Audience,
            "Choose Only me or Topic members.".to_owned()
        )]
    );
    assert_eq!(model.retry.request, None, "nothing is sent");
    // A token outside the two is no choice either.
    model.edit(SettingsEdit::Audience("Everyone".into()));
    assert!(matches!(model.submit(topic()), Submission::Invalid(_)));
    // Positive control: an explicit audience is sent for the form's scope.
    model.edit(SettingsEdit::Audience(
        crate::machine_text::AUDIENCE_ONLY_ME.into(),
    ));
    let request = sent(model.submit(topic()));
    assert_eq!(request.scope, "Topic");
    assert_eq!(request.audience, "Only me");
    assert_eq!(request.topic_id, topic());
    assert_ne!(request.command_id, Uuid::nil());
    // The server's refusal names the audience of the form's own scope, and
    // is tied to that form's audience only.
    for scope in [SharingScopeKey::Workspace, SharingScopeKey::Topic] {
        let draft = SharingDefaultDraft {
            scope,
            audience: String::new(),
        };
        let other = match scope {
            SharingScopeKey::Workspace => SharingScopeKey::Topic,
            SharingScopeKey::Topic => SharingScopeKey::Workspace,
        };
        assert_eq!(
            SharingDefaultSpec::server_field_in(
                &draft,
                crate::test_support::refusal(audience_refusal(scope))
            ),
            Some(SettingsField::Audience)
        );
        assert_eq!(
            SharingDefaultSpec::server_field_in(
                &draft,
                crate::test_support::refusal(audience_refusal(other))
            ),
            None
        );
        assert!(server_code_is_linked(audience_refusal(scope)));
    }
}

#[test]
fn an_untouched_default_is_the_read_and_lands_on_the_saved_value() {
    let ctx = topic_ctx(Some("Topic members"));
    let model = FormModel::<SharingDefaultSpec>::default();
    assert_eq!(model.shown(&ctx).audience, "Topic members");
    let mut model = model;
    model.pin(&ctx);
    model.edit(SettingsEdit::Audience(
        crate::machine_text::AUDIENCE_ONLY_ME.into(),
    ));
    let request = sent(model.submit(topic()));
    assert_eq!(
        request.landing(&()),
        Some(Landing::SettingsSharing {
            scope: SharingScopeKey::Topic,
            audience: "Only me".into(),
        })
    );
    let workspace = SetSharingDefaultWire {
        scope: "Workspace".into(),
        ..request
    };
    assert_eq!(
        workspace.landing(&()),
        Some(Landing::SettingsSharing {
            scope: SharingScopeKey::Workspace,
            audience: "Only me".into(),
        })
    );
}

#[test]
fn a_denied_default_is_said_in_the_catalogs_words_and_keeps_no_request() {
    let mut model = FormModel::<SharingDefaultSpec>::default();
    model.pin(&topic_ctx(None));
    model.edit(SettingsEdit::Audience(
        crate::machine_text::AUDIENCE_ONLY_ME.into(),
    ));
    let first = sent(model.submit(topic()));
    let generation = model.generation;
    let denied = crate::test_support::refusal(ideapot_wire::MessageCodeWire::Denied);
    model.settle(
        generation,
        Err(crate::test_support::coded(
            ideapot_wire::MessageCodeWire::Denied,
        )),
    );
    // A refusal is a confirmed outcome: nothing is retained, the input is.
    assert_eq!(model.retry.request, None);
    assert_eq!(model.draft.audience, "Only me");
    assert_eq!(model.status, Some(FormStatus::Rejected(denied)));
    assert_eq!(
        shown_status(model.status.clone()),
        Some(FormStatus::Refused(Msg::SharingDenied))
    );
    let next = sent(model.submit(topic()));
    assert_ne!(next.command_id, first.command_id, "a new command");
    let html = render(
        SharingHarness,
        SharingHarnessProps {
            scope: SharingScopeKey::Topic,
            issues: Issues::none(),
            status: Some(FormStatus::Rejected(denied)),
        },
    );
    assert!(
        html.contains("Not saved: only designated sharing administrators can change defaults."),
        "{html}"
    );
    assert!(!html.contains("This request is not allowed"), "{html}");
    // Positive control: any other refusal is worded from its code.
    let not_found = crate::test_support::refusal(ideapot_wire::MessageCodeWire::NotFound);
    let other = render(
        SharingHarness,
        SharingHarnessProps {
            scope: SharingScopeKey::Topic,
            issues: Issues::none(),
            status: Some(FormStatus::Rejected(not_found)),
        },
    );
    assert!(other.contains(&en(Msg::FormRejected(not_found))), "{other}");
}

#[test]
fn a_conflicting_save_is_the_shared_conflict() {
    let conflict = policy_failure(crate::test_support::coded(
        ideapot_wire::MessageCodeWire::RequestConflict,
    ));
    assert_eq!(
        crate::command::failure(&conflict),
        crate::command::Failure::Conflict
    );
    // Every other failure is left as the server sent it.
    for code in [
        ideapot_wire::MessageCodeWire::Denied,
        ideapot_wire::MessageCodeWire::Unavailable,
        audience_refusal(SharingScopeKey::Topic),
    ] {
        assert_eq!(
            policy_failure(crate::test_support::coded(code)),
            crate::test_support::coded(code)
        );
    }
    let offline = policy_failure(lost());
    assert_eq!(
        crate::command::failure(&offline),
        crate::command::Failure::Unknown
    );
}

#[test]
fn a_lost_notification_save_resends_the_same_command() {
    let read = Some(NotificationSettingsWire {
        expert_requests: NotificationDeliveryWire::Immediate,
        changes_affecting_me: NotificationDeliveryWire::DailySummary,
    });
    let mut model = FormModel::<NotificationSpec>::default();
    assert_eq!(
        model.shown(&read),
        NotificationDraft {
            expert_requests: NotificationDeliveryWire::Immediate,
            changes_affecting_me: NotificationDeliveryWire::DailySummary,
        }
    );
    model.pin(&read);
    model.edit(SettingsEdit::Delivery(
        SettingsField::ExpertRequests,
        NotificationDeliveryWire::DailySummary,
    ));
    let first = sent(model.submit(topic()));
    assert_eq!(
        first.expert_requests,
        NotificationDeliveryWire::DailySummary
    );
    assert_eq!(
        first.changes_affecting_me,
        NotificationDeliveryWire::DailySummary
    );
    let generation = model.generation;
    model.settle(generation, Err(lost()));
    assert_eq!(model.status, Some(FormStatus::Unknown));
    assert!(model.unsettled());
    // A change while unconfirmed sends nothing.
    model.edit(SettingsEdit::Delivery(
        SettingsField::ChangesAffectingMe,
        NotificationDeliveryWire::Immediate,
    ));
    assert_eq!(model.submit(topic()), Submission::Edited);
    assert_eq!(model.status, Some(FormStatus::UnconfirmedEdited));
    // The same input again is the same request, command id included.
    model.edit(SettingsEdit::Delivery(
        SettingsField::ChangesAffectingMe,
        NotificationDeliveryWire::DailySummary,
    ));
    let again = sent(model.submit(topic()));
    assert_eq!(again, first);
    // Its confirmation lands on what the server saved.
    let saved = NotificationSettingsWire {
        expert_requests: NotificationDeliveryWire::DailySummary,
        changes_affecting_me: NotificationDeliveryWire::DailySummary,
    };
    assert_eq!(
        again.landing(&saved),
        Some(Landing::SettingsNotifications {
            expert_requests: NotificationDeliveryWire::DailySummary,
            changes_affecting_me: NotificationDeliveryWire::DailySummary,
        })
    );
}

// ── The forms in a locale ──────────────────────────────────────────────────

/// The three S-12 forms open: the two sharing defaults with their problem
/// and the notification settings, in `text`'s locale.
#[component]
fn OpenFormsHarness(text: Text) -> Element {
    use_context_provider(|| text.locale());
    let open = || {
        let mut on_demand = OnDemand::default();
        on_demand.opened();
        on_demand
    };
    let slots = [use_signal(open), use_signal(open), use_signal(open)];
    let invalid = || {
        Issues::new(vec![Issue {
            field: SettingsField::Audience,
            message: Msg::ChooseSharingAudience,
        }])
    };
    let read = NotificationDraft {
        expert_requests: NotificationDeliveryWire::Immediate,
        changes_affecting_me: NotificationDeliveryWire::DailySummary,
    };
    rsx! {
        for (index , scope) in [SharingScopeKey::Workspace, SharingScopeKey::Topic].into_iter().enumerate() {
            crate::form::FormDisclosureView {
                key: "{index}",
                base: sharing_base(scope),
                label: if scope == SharingScopeKey::Workspace { Msg::WorkspaceDefaultOpen } else { Msg::TopicDefaultOpen },
                outcome: Msg::SharingDefaultSaved,
                offered: true,
                on_demand: slots[index],
                SharingDefaultView {
                    base: sharing_base(scope),
                    scope,
                    draft: SharingDefaultDraft { scope, audience: String::new() },
                    issues: invalid(),
                    status: Some(FormStatus::Invalid(1)),
                    busy: false,
                }
            }
        }
        crate::form::FormDisclosureView {
            base: NOTIFICATIONS_BASE,
            label: Msg::NotificationsOpen,
            outcome: Msg::NotificationsSaved,
            offered: true,
            on_demand: slots[2],
            NotificationsView { base: NOTIFICATIONS_BASE, draft: read, status: None, busy: false }
        }
    }
}

/// The three S-12 forms open, in `text`'s locale.
pub(crate) fn render_open_forms_in(text: Text) -> String {
    render(OpenFormsHarness, OpenFormsHarnessProps { text })
}

#[test]
fn the_open_settings_forms_say_their_problem_on_the_audience() {
    let html = render_open_forms_in(Text::english());
    for base in [WORKSPACE_BASE, TOPIC_BASE] {
        assert!(
            linked(
                &html,
                &format!("{base}-audience"),
                "Choose Only me or Topic members."
            ),
            "{base}: {html}"
        );
        assert!(
            html.contains(&format!("id=\"{base}-form-element\"")),
            "{html}"
        );
        assert!(html.contains("novalidate"), "{html}");
    }
    assert_eq!(
        html.matches("Not submitted: 1 field needs attention.")
            .count(),
        2
    );
    // The notification form: two groups of two radios, the fixed line
    // before its submit.
    assert_eq!(html.matches("class=\"choice-group\"").count(), 2, "{html}");
    assert_eq!(html.matches("type=\"radio\"").count(), 4, "{html}");
    let note = html
        .find("Dissent and conditional premises: always shown immediately. This cannot be turned off.")
        .expect("the fixed line");
    let submit = html.find("Save notification settings").expect("the submit");
    assert!(note < submit, "{html}");
}

// ── The frame's refusal ────────────────────────────────────────────────────

#[derive(Clone, Copy)]
struct FrameProbe {
    reload: Signal<u64>,
    revision: Signal<u64>,
    forms: Signal<Option<SettingsForms>>,
}

fn unanswered<W>(
    _topic: String,
    _minimum: Option<String>,
) -> std::future::Pending<Result<ideapot_wire::ReflectedReadWire<W>, ServerFnError>> {
    std::future::pending()
}

/// The frame's settings stores beside the reads a coded refusal reaches:
/// once `reload` counts a read again, the topic is refused. No screen
/// draws a form.
#[component]
fn StoresHarness() -> Element {
    use crate::topic_frame::{
        use_frame_refusal, use_panel_read, FrameLatch, FrameRead, PanelFrame, ReadTriggers,
    };
    let probe = use_context::<FrameProbe>();
    let latch = use_signal(FrameLatch::default);
    let (understanding_revision, agreement_revision) = (use_signal(|| 0_u64), use_signal(|| 0_u64));
    let understanding = use_panel_read(
        FrameRead::Understanding,
        &[],
        "topic".into(),
        understanding_revision,
        probe.reload,
        latch,
        unanswered,
    );
    let agreement = use_panel_read(
        FrameRead::Agreement,
        &[],
        "topic".into(),
        agreement_revision,
        probe.reload,
        latch,
        unanswered,
    );
    let concepts = crate::relation_list::use_concepts_read_from(
        "topic".into(),
        probe.revision,
        probe.reload,
        latch,
        use_signal(|| false),
        unanswered,
    );
    let triggers = ReadTriggers {
        revision: probe.revision,
        reload: probe.reload,
        active: Some(use_signal(|| false)),
    };
    let forms = use_settings_forms(probe.revision);
    let assistant = crate::private_facilitator::use_assistant_state();
    let unstarted = crate::topic_frame::use_unstarted_reads(latch);
    let panels = PanelFrame {
        understanding,
        agreement,
        concepts,
        impact: crate::topic_frame::use_impact_read_from(
            "topic".into(),
            triggers,
            latch,
            unanswered,
        ),
        executions: crate::topic_frame::use_executions_read_from(
            "topic".into(),
            triggers,
            latch,
            unanswered,
        ),
        artifacts: crate::topic_frame::use_artifacts_read_from(
            "topic".into(),
            triggers,
            latch,
            unanswered,
        ),
        handoff_read: crate::topic_frame::use_handoff_read_from(
            "topic".into(),
            triggers,
            latch,
            unanswered,
        ),
        client_relay: unstarted.client_relay,
        client_relay_summary: unstarted.client_relay_summary,
        sharing_policy: unstarted.sharing_policy,
        connector_scopes: unstarted.connector_scopes,
        understanding_forms: crate::understanding_forms::use_understanding_forms(
            understanding_revision,
        ),
        agreement_forms: crate::agreement_forms::use_agreement_forms(agreement_revision),
        concept_forms: crate::concept_forms::use_concept_forms(probe.revision),
        impact_forms: crate::impact_forms::use_impact_forms(probe.revision, agreement_revision),
        artifact_forms: crate::artifact_forms::use_artifact_forms(probe.revision),
        client_relay_forms: crate::client_relay_forms::use_client_relay_forms(probe.revision),
        settings_forms: forms,
        handoff: crate::handoff_forms::use_idle_handoff("topic".into()),
        assistant,
        sharing: crate::sharing_preview::use_sharing_state(assistant.session, use_signal(|| 0_u64)),
        expert: crate::expert_records::use_expert_state(assistant.session_revision),
        suggestions: crate::wording_suggestions::use_suggestion_state(assistant.session),
        open: use_signal(|| false),
        attention: crate::attention::use_topic_attention_from(
            "topic".into(),
            probe.reload,
            latch,
            use_signal(|| false),
            crate::attention::fixtures::unanswered_list,
        ),
    };
    let refused = ((probe.reload)() > 0).then_some(crate::refusal::Refusal::TopicUnavailable);
    let purge = use_callback(|_: crate::refusal::Refusal| {});
    let refusal = use_frame_refusal(refused, None, panels, latch, purge);
    use_hook(|| {
        let mut handed = probe.forms;
        handed.set(Some(forms));
    });
    rsx! {
        p { "refusal={refusal:?}" }
    }
}

#[test]
fn a_coded_refusal_clears_every_settings_draft() {
    let mut dom = VirtualDom::new(StoresHarness);
    crate::test_support::provide_frame_roots(&mut dom);
    let probe = dom.in_scope(ScopeId::ROOT, || FrameProbe {
        reload: Signal::new(0),
        revision: Signal::new(0),
        forms: Signal::new(None),
    });
    dom.provide_root_context(probe);
    dom.rebuild_in_place();
    let settle = |dom: &mut VirtualDom| {
        for _ in 0..8 {
            dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        }
    };
    settle(&mut dom);
    let forms = dom.in_runtime(|| *probe.forms.peek()).expect("the stores");
    let (topic_default, notifications) = dom.in_runtime(|| {
        (
            forms.sharing.slot(sharing_key(SharingScopeKey::Topic)),
            forms.notifications.slot(Uuid::nil()),
        )
    });
    // A topic default whose answer was lost, and an open notification draft.
    let generation = dom.in_runtime(|| {
        let (mut model, mut on_demand) = (topic_default.model, topic_default.on_demand);
        on_demand.write().opened();
        let mut model = model.write();
        model.pin(&topic_ctx(None));
        model.edit(SettingsEdit::Audience(
            crate::machine_text::AUDIENCE_ONLY_ME.into(),
        ));
        sent(model.submit(topic()));
        let generation = model.generation;
        model.settle(generation, Err(lost()));
        let mut notification = notifications.model;
        let mut notification = notification.write();
        notification.pin(&Some(NotificationSettingsWire {
            expert_requests: NotificationDeliveryWire::Immediate,
            changes_affecting_me: NotificationDeliveryWire::Immediate,
        }));
        notification.edit(SettingsEdit::Delivery(
            SettingsField::ExpertRequests,
            NotificationDeliveryWire::DailySummary,
        ));
        generation
    });
    // Positive control: nothing is refused yet, the drafts are there.
    assert!(dioxus_ssr::render(&dom).contains("refusal=None"));
    dom.in_runtime(|| {
        assert!(topic_default.model.peek().unsettled());
        assert!(!notifications.model.peek().following);
    });
    dom.in_runtime(|| {
        let mut reload = probe.reload;
        reload += 1;
    });
    settle(&mut dom);
    let page = dioxus_ssr::render(&dom);
    assert!(page.contains("refusal=Some(TopicUnavailable)"), "{page}");
    dom.in_runtime(|| {
        let model = topic_default.model.peek();
        assert_eq!(model.draft, SharingDefaultDraft::default());
        assert!(!model.unsettled());
        assert_eq!(model.retry.request, None);
        assert!(model.following);
        assert!(!topic_default.on_demand.peek().open);
        assert!(notifications.model.peek().following);
        assert_eq!(
            notifications.model.peek().draft,
            NotificationDraft::default()
        );
    });
    dom.in_runtime(|| {
        // A late answer of a request sent before the refusal settles nothing.
        let mut answering = topic_default.model;
        assert!(answering.write().settle(generation, Ok(())).is_none());
    });
}
