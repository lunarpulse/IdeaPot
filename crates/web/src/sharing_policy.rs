// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-12: member-visible sharing defaults, with server-authoritative administrator writes.
use crate::workbench::Fields;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{SetSharingDefaultWire, SharingPolicyWire};

#[cfg(feature = "server")]
fn policy_error(
    error: ideapot_application::services::sharing_policy::SharingPolicyError,
) -> ServerFnError {
    use ideapot_application::services::sharing_policy::SharingPolicyError;
    ServerFnError::new(match error {
        SharingPolicyError::Unauthenticated | SharingPolicyError::NotFound => "not found".into(),
        SharingPolicyError::Denied => "denied".into(),
        SharingPolicyError::Conflict => "conflict".into(),
        SharingPolicyError::Storage => "unavailable".into(),
        SharingPolicyError::Invalid(message) => message,
    })
}

#[server(endpoint = "read_sharing_policy")]
pub async fn read_sharing_policy(topic_id: String) -> Result<SharingPolicyWire, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let state = crate::app_state::app_state();
    ideapot_application::services::sharing_policy::read_sharing_policy(
        state.ledger_reader.as_ref(),
        state
            .topic_access
            .as_deref()
            .ok_or_else(|| ServerFnError::new("unavailable"))?,
        &principal,
        topic_id,
    )
    .await
    .map_err(policy_error)
}

#[cfg(feature = "server")]
fn default_selection(
    request: &SetSharingDefaultWire,
) -> Result<
    (
        ideapot_application::SharingScope,
        ideapot_application::SharingAudience,
    ),
    ServerFnError,
> {
    use ideapot_application::{SharingAudience, SharingScope};
    let scope = match request.scope.as_str() {
        "Workspace" => SharingScope::Workspace,
        "Topic" => SharingScope::Topic {
            topic_id: request.topic_id,
        },
        _ => return Err(ServerFnError::new("Choose Workspace or Topic.")),
    };
    let audience = match request.audience.as_str() {
        "Only me" => SharingAudience::OnlyMe,
        "Topic members" => SharingAudience::TopicMembers,
        _ => return Err(ServerFnError::new("Choose Only me or Topic members.")),
    };
    Ok((scope, audience))
}

#[server(endpoint = "set_sharing_default")]
pub async fn set_sharing_default(request: SetSharingDefaultWire) -> Result<(), ServerFnError> {
    use ideapot_application::services::sharing_policy::SharingPolicyCommandPorts;
    let principal = crate::workbench::principal().await?;
    let state = crate::app_state::app_state();
    let access = state
        .topic_access
        .as_deref()
        .ok_or_else(|| ServerFnError::new("unavailable"))?;
    // Context membership is enforced by the receipt-aware application command,
    // never before replay/digest checks and never from a client role claim.
    let (scope, audience) = default_selection(&request)?;
    ideapot_application::services::sharing_policy::set_sharing_default(
        SharingPolicyCommandPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(|| ServerFnError::new("unavailable"))?,
            ledger: state.ledger_reader.as_ref(),
            ids: state.id_port.as_ref(),
            clock: state.clock_port.as_ref(),
        },
        access,
        &principal,
        scope,
        audience,
        request.command_id,
        Some(request.topic_id),
    )
    .await
    .map_err(policy_error)
}

/// Workspace is intentionally one deployment-wide scope, not a tenant entity.
#[component]
pub fn SharingSettings(topic_id: String) -> Element {
    let mut revision = use_signal(|| 0_u64);
    let mut saved = use_signal(|| false);
    let mut policy = use_resource(use_reactive!(|topic_id| {
        let _ = revision();
        async move {
            let id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
            read_sharing_policy(topic_id)
                .await
                .map(|policy| (id, policy))
        }
    }));
    rsx! {
        main { class: "mx-auto w-full max-w-4xl px-4 py-8", "data-component": "sharing-settings",
            match &*policy.read() {
                Some(Ok((id, data))) => rsx! {
                    Link { to: crate::Route::Topic { id: id.to_string() }, class: "underline", "← Topic" }
                    h2 { class: "mt-4 text-display", "Sharing settings" }
                    PolicyContent { topic_id: *id, policy: data.clone(), revision: revision(), oncommitted: move |_| { saved.set(true); revision += 1; } }
                    button { r#type: "button", class: "mt-3 underline", onclick: move |_| { revision += 1; policy.restart(); }, "Reload sharing settings" }
                    if saved() { p { role: "status", "Sharing default saved." } }
                    crate::attention::NotificationSettings {}
                },
                Some(Err(error)) => rsx! {
                    SharingUnavailable { gone: error.to_string().contains("not found") }
                },
                None => rsx! { p { role: "status", "Loading sharing settings…" } },
            }
        }
    }
}

/// The settled error state. Its heading is an `h2`: the page's one `h1` is the
/// shell's (context header, or the area heading when it names no topic).
#[component]
fn SharingUnavailable(gone: bool) -> Element {
    rsx! {
        section { role: "alert",
            h2 { if gone { "Topic unavailable" } else { "Sharing settings unavailable" } }
            p { "Sharing settings could not be loaded." }
        }
    }
}

#[component]
fn PolicyContent(
    topic_id: Uuid,
    policy: SharingPolicyWire,
    revision: u64,
    oncommitted: EventHandler<()>,
) -> Element {
    rsx! {
        PolicyDetails { policy: policy.clone() }
        if policy.can_edit {
            {rsx! { SharingDefaultForm { key: "workspace-{revision}", topic_id, scope: "Workspace", initial: policy.workspace_default, oncommitted } }}
            {rsx! { SharingDefaultForm { key: "topic-{revision}", topic_id, scope: "Topic", initial: policy.topic_default, oncommitted } }}
        }
    }
}

#[component]
fn PolicyDetails(policy: SharingPolicyWire) -> Element {
    rsx! {
        p { class: "mt-3", "Workspace means this entire deployment: one shared default, not separate workspaces or tenants." }
        p { "Topic defaults override the workspace default. Defaults only preselect visibility for new materials and stances; you can change that selection before submitting." }
        p { "Changing defaults does not change existing materials, stances, shares, or AI conversations. AI conversations, summaries, and session insights still start private and require explicit sharing." }
        dl { class: "mt-4",
            dt { "Effective default" } dd { "{policy.effective_default.as_deref().unwrap_or(\"Not set\")}" }
            dt { "Source" } dd { "{policy.source.as_deref().unwrap_or(\"Not set\")}" }
            dt { "Workspace default" } dd { "{policy.workspace_default.as_deref().unwrap_or(\"Not set\")}" }
            dt { "Topic default" } dd { "{policy.topic_default.as_deref().unwrap_or(\"Not set\")}" }
        }
        if policy.can_edit {
            p { "You can edit sharing defaults. Administrator designation is managed only through the CLI." }
        } else {
            p { "Only designated sharing administrators can change defaults." }
        }
    }
}

#[component]
fn SharingDefaultForm(
    topic_id: Uuid,
    scope: &'static str,
    initial: Option<String>,
    oncommitted: EventHandler<()>,
) -> Element {
    let mut audience = use_signal(|| initial.unwrap_or_default());
    let mut retry = use_signal(|| None::<SetSharingDefaultWire>);
    let mut pending = use_signal(|| false);
    let mut message = use_signal(|| None::<String>);
    let workspace = scope == "Workspace";
    let form_label = if workspace {
        "Workspace sharing default"
    } else {
        "Topic sharing default"
    };
    let audience_label = if workspace {
        "Workspace audience"
    } else {
        "Topic audience"
    };
    let button_label = if workspace {
        "Save workspace default"
    } else {
        "Save topic default"
    };
    rsx! {
        form { "aria-label": form_label, class: "mt-5 rounded border border-rule p-4",
            onsubmit: move |event| {
                event.prevent_default();
                if pending() { return; }
                if audience().is_empty() { message.set(Some("Choose Only me or Topic members.".into())); return; }
                let selected = audience();
                let request = retry().filter(|request| request.audience == selected).unwrap_or_else(|| SetSharingDefaultWire {
                    command_id: Uuid::now_v7(), topic_id, scope: scope.into(), audience: selected,
                });
                retry.set(Some(request.clone()));
                pending.set(true);
                message.set(None);
                spawn(async move {
                    match set_sharing_default(request).await {
                        Ok(()) => { retry.set(None); message.set(Some("Sharing default saved.".into())); oncommitted.call(()); }
                        Err(error) => {
                            let text = if error.to_string().contains("conflict") {
                                "Sharing settings changed. Reload sharing settings before trying again.".into()
                            } else if error.to_string().contains("denied") || error.to_string().contains("not found") {
                                "Sharing default was not saved. Access or administrator permission is required.".into()
                            } else { format!("Sharing default was not saved: {error}") };
                            message.set(Some(text));
                        }
                    }
                    pending.set(false);
                });
            },
            fieldset { disabled: pending(),
                legend { "{form_label}" }
                label { class: "flex flex-col gap-1", "{audience_label}"
                    select { value: "{audience}", onchange: move |event| { audience.set(event.value()); message.set(None); },
                        option { value: "", "Choose explicitly" }
                        option { value: "Only me", "Only me" }
                        option { value: "Topic members", "Topic members" }
                    }
                }
                button { r#type: "submit", class: "mt-3 rounded border border-rule px-4 py-3", if pending() { "Saving…" } else { "{button_label}" } }
            }
            if let Some(text) = message() { p { role: "status", "{text}" } }
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum RegistrationKind {
    Material,
    Stance,
}

impl RegistrationKind {
    fn field(self) -> &'static str {
        match self {
            Self::Material => "Audience",
            Self::Stance => "Visibility",
        }
    }

    pub(crate) fn audience(self, policy: &SharingPolicyWire) -> Option<&str> {
        match (self, policy.effective_default.as_deref()) {
            (Self::Material, Some("Only me")) => Some("Only me"),
            (Self::Material, Some("Topic members")) => Some("Topic members"),
            (Self::Stance, Some("Only me")) => Some("Holder"),
            (Self::Stance, Some("Topic members")) => Some("TopicMembers"),
            _ => None,
        }
    }
}

fn preselect_registration(fields: &mut Fields, policy: &SharingPolicyWire, kind: RegistrationKind) {
    if let Some(audience) = kind.audience(policy) {
        // An explicit selection (including returning to Choose explicitly) wins,
        // even when the policy request finishes after the user starts editing.
        fields
            .entry(kind.field().into())
            .or_insert_with(|| audience.into());
    }
}

/// A committed or explicitly discarded registration draft remounts its policy loader.
/// Never call this for a live refresh or a rejected submission whose inputs are retained.
pub(crate) fn reset_registration_default(
    fields: &mut Fields,
    kind: RegistrationKind,
    generation: &mut u64,
) {
    fields.remove(kind.field());
    *generation += 1;
}

/// Loaded once per new registration draft. Policy refreshes never rewrite a draft.
#[component]
pub(crate) fn RegistrationDefault(
    topic_id: Uuid,
    kind: RegistrationKind,
    fields: Signal<Fields>,
) -> Element {
    let policy = use_resource(move || read_sharing_policy(topic_id.to_string()));
    use_effect(move || {
        if let Some(Ok(policy)) = &*policy.read() {
            if !fields.peek().contains_key(kind.field()) && kind.audience(policy).is_some() {
                preselect_registration(&mut fields.write(), policy, kind);
            }
        }
    });
    let content = match &*policy.read() {
        Some(Ok(policy)) => rsx! { DefaultSource { policy: policy.clone() } },
        Some(Err(_)) => {
            rsx! { p { role: "alert", "Sharing defaults could not be loaded. Choose visibility explicitly." } }
        }
        None => rsx! { p { "Loading sharing default…" } },
    };
    content
}

#[component]
fn DefaultSource(policy: SharingPolicyWire) -> Element {
    rsx! {
        p { "data-component": "sharing-default-source",
            if let (Some(audience), Some(source)) = (&policy.effective_default, &policy.source) {
                "Default: {audience} · {source}. You can change this selection."
            } else {
                "No sharing default is set. Choose explicitly."
            }
        }
    }
}

#[cfg(test)]
mod unavailable_tests {
    use super::*;

    #[test]
    fn the_settled_error_state_adds_no_level_one_heading() {
        for gone in [true, false] {
            let mut vdom =
                VirtualDom::new_with_props(SharingUnavailable, SharingUnavailableProps { gone });
            vdom.rebuild_in_place();
            let html = dioxus_ssr::render(&vdom);
            assert!(!html.contains("<h1"), "{html}");
            assert!(html.contains("<h2"), "{html}");
            assert!(
                html.contains(if gone {
                    "Topic unavailable"
                } else {
                    "Sharing settings unavailable"
                }),
                "{html}"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn policy(audience: Option<&str>, source: Option<&str>) -> SharingPolicyWire {
        SharingPolicyWire {
            workspace_default: audience.map(str::to_owned),
            topic_default: None,
            effective_default: audience.map(str::to_owned),
            source: source.map(str::to_owned),
            can_edit: false,
        }
    }

    #[test]
    fn absent_policy_keeps_both_registration_choices_explicit() {
        let policy = policy(None, None);
        for kind in [RegistrationKind::Material, RegistrationKind::Stance] {
            let mut fields = Fields::new();
            preselect_registration(&mut fields, &policy, kind);
            assert!(fields.is_empty());
        }
        let mut vdom = VirtualDom::new_with_props(DefaultSource, DefaultSourceProps { policy });
        vdom.rebuild_in_place();
        assert!(dioxus_ssr::render(&vdom).contains("No sharing default is set. Choose explicitly."));
    }

    #[test]
    fn effective_default_maps_to_concrete_editable_form_values() {
        for (audience, material, stance) in [
            ("Only me", "Only me", "Holder"),
            ("Topic members", "Topic members", "TopicMembers"),
        ] {
            for source in ["Topic default", "Workspace default"] {
                let policy = policy(Some(audience), Some(source));
                let mut material_fields = Fields::new();
                preselect_registration(&mut material_fields, &policy, RegistrationKind::Material);
                assert_eq!(
                    material_fields.get("Audience").map(String::as_str),
                    Some(material)
                );
                let mut stance_fields = Fields::new();
                preselect_registration(&mut stance_fields, &policy, RegistrationKind::Stance);
                assert_eq!(
                    stance_fields.get("Visibility").map(String::as_str),
                    Some(stance)
                );
                let mut vdom =
                    VirtualDom::new_with_props(DefaultSource, DefaultSourceProps { policy });
                vdom.rebuild_in_place();
                let html = dioxus_ssr::render(&vdom);
                assert!(html.contains(source));
                assert!(html.contains(audience));
                assert!(html.contains("You can change this selection."));
            }
        }
    }

    #[test]
    fn loaded_or_changed_policy_never_replaces_a_concrete_or_explicitly_empty_choice() {
        for kind in [RegistrationKind::Material, RegistrationKind::Stance] {
            for selection in ["", "Only me", "Topic members", "Holder", "TopicMembers"] {
                let mut fields = Fields::from([(kind.field().into(), selection.into())]);
                for audience in ["Only me", "Topic members"] {
                    preselect_registration(
                        &mut fields,
                        &policy(Some(audience), Some("Workspace default")),
                        kind,
                    );
                    assert_eq!(
                        fields.get(kind.field()).map(String::as_str),
                        Some(selection)
                    );
                }
            }
        }
    }

    #[test]
    fn successive_registration_drafts_reload_defaults_but_preserve_active_choices() {
        for kind in [RegistrationKind::Material, RegistrationKind::Stance] {
            let mut generation = 0;
            let mut fields = Fields::new();
            for (index, audience) in [
                Some("Only me"),
                Some("Topic members"),
                None,
                Some("Only me"),
            ]
            .into_iter()
            .enumerate()
            {
                let policy = policy(audience, audience.map(|_| "Workspace default"));
                preselect_registration(&mut fields, &policy, kind);
                assert_eq!(
                    fields.get(kind.field()).map(String::as_str),
                    kind.audience(&policy)
                );
                assert_eq!(generation, index as u64);
                // User changes, including Choose explicitly, survive within this draft.
                fields.insert(kind.field().into(), String::new());
                preselect_registration(&mut fields, &policy, kind);
                assert_eq!(fields.get(kind.field()).map(String::as_str), Some(""));
                reset_registration_default(&mut fields, kind, &mut generation);
                assert!(!fields.contains_key(kind.field()));
            }
            assert_eq!(generation, 4);
        }
    }

    #[test]
    fn explicitly_discarded_material_draft_reloads_current_policy_even_after_fields_clear() {
        let mut fields = Fields::from([
            ("Audience".into(), "Only me".into()),
            ("Material title".into(), "Rejected draft".into()),
        ]);
        let mut generation = 0;
        // Explicit reload discards the conflicted draft before restarting its loader.
        fields.clear();
        reset_registration_default(&mut fields, RegistrationKind::Material, &mut generation);
        assert_eq!(generation, 1);
        assert!(fields.is_empty());
        preselect_registration(
            &mut fields,
            &policy(Some("Topic members"), Some("Topic default")),
            RegistrationKind::Material,
        );
        assert_eq!(
            fields.get("Audience").map(String::as_str),
            Some("Topic members")
        );
        assert!(!fields.contains_key("Material title"));
        fields.clear();
        reset_registration_default(&mut fields, RegistrationKind::Material, &mut generation);
        preselect_registration(&mut fields, &policy(None, None), RegistrationKind::Material);
        assert_eq!(generation, 2);
        assert!(
            fields.is_empty(),
            "no policy still requires an explicit choice"
        );
    }

    #[test]
    fn member_details_show_values_and_deployment_scope_without_roster_or_editor() {
        let mut policy = policy(Some("Only me"), Some("Workspace default"));
        policy.topic_default = Some("Topic members".into());
        policy.effective_default = Some("Topic members".into());
        policy.source = Some("Topic default".into());
        let mut vdom = VirtualDom::new_with_props(PolicyDetails, PolicyDetailsProps { policy });
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        for text in [
            "Effective default",
            "Source",
            "Workspace default",
            "Topic default",
            "Only me",
            "Topic members",
            "entire deployment",
            "does not change existing materials",
            "Only designated sharing administrators can change defaults.",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(!html.contains("<form"));
        assert!(!html.contains("<select"));
    }

    #[cfg(feature = "server")]
    #[test]
    fn server_boundary_accepts_only_exact_scope_and_audience_values() {
        use ideapot_application::{SharingAudience, SharingScope};
        let mut request = SetSharingDefaultWire {
            command_id: Uuid::from_u128(1),
            topic_id: Uuid::from_u128(2),
            scope: "Topic".into(),
            audience: "Only me".into(),
        };
        assert_eq!(
            default_selection(&request).unwrap(),
            (
                SharingScope::Topic {
                    topic_id: request.topic_id
                },
                SharingAudience::OnlyMe
            )
        );
        request.scope = "Workspace".into();
        request.audience = "Topic members".into();
        assert_eq!(
            default_selection(&request).unwrap(),
            (SharingScope::Workspace, SharingAudience::TopicMembers)
        );
        for invalid in ["", "Holder", "TopicMembers", "Everyone", "only me"] {
            request.audience = invalid.into();
            assert!(default_selection(&request).is_err());
        }
        request.audience = "Only me".into();
        for invalid in ["", "workspace", "Other topic"] {
            request.scope = invalid.into();
            assert!(default_selection(&request).is_err());
        }
    }

    #[cfg(feature = "server")]
    #[test]
    fn unauthenticated_and_inaccessible_policy_reads_have_identical_errors() {
        use ideapot_application::services::sharing_policy::SharingPolicyError;
        assert_eq!(
            policy_error(SharingPolicyError::Unauthenticated).to_string(),
            policy_error(SharingPolicyError::NotFound).to_string()
        );
    }

    #[component]
    fn PolicyHarness(policy: SharingPolicyWire) -> Element {
        rsx! { PolicyContent { topic_id: Uuid::from_u128(2), policy, revision: 0, oncommitted: move |_| {} } }
    }

    #[test]
    fn only_administrator_policy_renders_both_scoped_editors() {
        for can_edit in [false, true] {
            let mut policy = policy(Some("Only me"), Some("Workspace default"));
            policy.can_edit = can_edit;
            let mut vdom = VirtualDom::new_with_props(PolicyHarness, PolicyHarnessProps { policy });
            vdom.rebuild_in_place();
            let html = dioxus_ssr::render(&vdom);
            for text in [
                "Workspace sharing default",
                "Topic sharing default",
                "Workspace audience",
                "Topic audience",
                "Save workspace default",
                "Save topic default",
            ] {
                assert_eq!(html.contains(text), can_edit, "{text}: {html}");
            }
            assert_eq!(html.contains("<select"), can_edit);
            assert_eq!(html.contains("<form"), can_edit);
            assert!(!html.contains("Designate administrator"));
        }
    }

    #[test]
    fn settings_route_has_the_required_topic_scoped_path() {
        let route = crate::Route::SharingSettings {
            topic_id: Uuid::from_u128(2).to_string(),
        };
        assert_eq!(
            route.to_string(),
            "/topics/00000000-0000-0000-0000-000000000002/sharing-settings"
        );
    }
}
