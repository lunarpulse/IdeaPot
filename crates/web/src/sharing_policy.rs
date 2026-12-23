// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-12's sharing policy server functions: the member-visible sharing
//! defaults and the server-authoritative administrator writes (the screen
//! is `settings_area`, its forms `settings_forms`), and the default a new
//! material or stance preselects.
use dioxus::prelude::*;
#[cfg(any(feature = "server", test))]
use ideapot_kernel::Uuid;
use ideapot_wire::connector::ConnectorScopesWire;
use ideapot_wire::{SetSharingDefaultWire, SharingPolicyWire};

#[cfg(feature = "server")]
fn policy_error(
    error: ideapot_application::services::sharing_policy::SharingPolicyError,
) -> ServerFnError {
    use ideapot_application::services::sharing_policy::SharingPolicyError;
    crate::refusal::refused(match error {
        SharingPolicyError::Unauthenticated | SharingPolicyError::NotFound => {
            ideapot_wire::MessageCodeWire::NotFound
        }
        SharingPolicyError::Denied => ideapot_wire::MessageCodeWire::Denied,
        SharingPolicyError::Conflict => ideapot_wire::MessageCodeWire::RequestConflict,
        SharingPolicyError::Storage => ideapot_wire::MessageCodeWire::Unavailable,
        SharingPolicyError::Invalid(code) => code,
    })
}

#[server(endpoint = "read_sharing_policy")]
pub async fn read_sharing_policy(topic_id: String) -> Result<SharingPolicyWire, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    let state = crate::app_state::app_state();
    ideapot_application::services::sharing_policy::read_sharing_policy(
        state.ledger_reader.as_ref(),
        state
            .topic_access
            .as_deref()
            .ok_or_else(crate::refusal::unavailable)?,
        &principal,
        topic_id,
    )
    .await
    .map_err(policy_error)
}

/// The topic's active connector scopes, read only (members of the topic
/// only), reflecting at least `minimum`. A non-member, an unknown topic and
/// a malformed id are the same coded refusal, so the frame latches them like
/// every other topic read; a failure of the store is a transient
/// `unavailable`. There is no write counterpart: scopes are granted and
/// revoked only through the CLI.
#[server(endpoint = "read_connector_scopes")]
pub async fn read_connector_scopes_reflected(
    topic_id: String,
    minimum: Option<String>,
) -> Result<ideapot_wire::ReflectedReadWire<ConnectorScopesWire>, ServerFnError> {
    use ideapot_application::connectors_config::ConnectorsConfig;
    use ideapot_application::ConnectorScopeError;
    let principal = crate::workbench::principal().await?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| crate::routes::topic_refused())?;
    let state = crate::app_state::app_state();
    let unavailable = crate::refusal::unavailable;
    let access = state.topic_access.as_deref().ok_or_else(unavailable)?;
    // The ledger head is read before the scopes, so the answer reflects at
    // least the position it is given.
    let position = access
        .topic_access_snapshot(topic_id)
        .await
        .map_err(|_| unavailable())?
        .ok_or_else(crate::routes::topic_refused)?
        .authorization_position;
    let empty = ConnectorsConfig::empty();
    let config = state
        .connector
        .as_deref()
        .map_or(&empty, |connector| connector.config());
    let scopes = ideapot_application::read_connector_scopes(
        state.ledger_reader.as_ref(),
        access,
        state.topic_content.as_deref().ok_or_else(unavailable)?,
        config,
        &principal,
        topic_id,
    )
    .await
    .map_err(|error| match error {
        ConnectorScopeError::NotFound | ConnectorScopeError::Denied => {
            crate::routes::topic_refused()
        }
        ConnectorScopeError::Conflict
        | ConnectorScopeError::Unavailable
        | ConnectorScopeError::Invalid(_) => unavailable(),
    })?;
    crate::live_updates::reflected(scopes, position, minimum)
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
        _ => return Err(crate::refusal::invalid_request()),
    };
    let audience = match request.audience.as_str() {
        crate::machine_text::AUDIENCE_ONLY_ME => SharingAudience::OnlyMe,
        crate::machine_text::AUDIENCE_TOPIC_MEMBERS => SharingAudience::TopicMembers,
        _ => {
            return Err(crate::refusal::refused(
                ideapot_wire::MessageCodeWire::Choose {
                    field: if matches!(scope, SharingScope::Workspace) {
                        ideapot_wire::RefusalFieldWire::WorkspaceAudience
                    } else {
                        ideapot_wire::RefusalFieldWire::TopicAudience
                    },
                },
            ))
        }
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
        .ok_or_else(crate::refusal::unavailable)?;
    // Context membership is enforced by the receipt-aware application command,
    // never before replay/digest checks and never from a client role claim.
    let (scope, audience) = default_selection(&request)?;
    ideapot_application::services::sharing_policy::set_sharing_default(
        SharingPolicyCommandPorts {
            commit: state
                .topic_commit
                .as_deref()
                .ok_or_else(crate::refusal::unavailable)?,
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

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum RegistrationKind {
    Material,
    Stance,
}

impl RegistrationKind {
    pub(crate) fn audience(self, policy: &SharingPolicyWire) -> Option<&str> {
        match (self, policy.effective_default.as_deref()) {
            (Self::Material, Some(crate::machine_text::AUDIENCE_ONLY_ME)) => {
                Some(crate::machine_text::AUDIENCE_ONLY_ME)
            }
            (Self::Material, Some(crate::machine_text::AUDIENCE_TOPIC_MEMBERS)) => {
                Some(crate::machine_text::AUDIENCE_TOPIC_MEMBERS)
            }
            (Self::Stance, Some(crate::machine_text::AUDIENCE_ONLY_ME)) => {
                Some(crate::machine_text::STANCE_ONLY_ME)
            }
            (Self::Stance, Some(crate::machine_text::AUDIENCE_TOPIC_MEMBERS)) => {
                Some(crate::machine_text::STANCE_TOPIC_MEMBERS)
            }
            _ => None,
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
            assert_eq!(kind.audience(&policy), None);
        }
    }

    #[test]
    fn effective_default_maps_to_concrete_editable_form_values() {
        for (audience, material, stance) in [
            ("Only me", "Only me", "Holder"),
            ("Topic members", "Topic members", "TopicMembers"),
        ] {
            for source in ["Topic default", "Workspace default"] {
                let policy = policy(Some(audience), Some(source));
                assert_eq!(RegistrationKind::Material.audience(&policy), Some(material));
                assert_eq!(RegistrationKind::Stance.audience(&policy), Some(stance));
            }
        }
        // A default that is not one of the two audiences maps to nothing.
        let unknown = policy(Some("Everyone"), Some("Workspace default"));
        for kind in [RegistrationKind::Material, RegistrationKind::Stance] {
            assert_eq!(kind.audience(&unknown), None);
        }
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
