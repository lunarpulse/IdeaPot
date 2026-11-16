// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-12's sharing policy server functions: the member-visible sharing
//! defaults and the server-authoritative administrator writes (the screen
//! is `settings_area`, its forms `settings_forms`), and the default a new
//! material or stance preselects.
use dioxus::prelude::*;
#[cfg(any(feature = "server", test))]
use ideapot_kernel::Uuid;
use ideapot_wire::{SetSharingDefaultWire, SharingPolicyWire};

/// The field names `SERVER_FIELD_ERRORS` ties the sharing default's refusal
/// to (none of them is another form's name).
pub(crate) const WORKSPACE_AUDIENCE_FIELD: &str = "Workspace audience";
pub(crate) const TOPIC_AUDIENCE_FIELD: &str = "Topic audience";

/// The server's scope tokens of a sharing default save.
pub(crate) const SCOPE_WORKSPACE: &str = "Workspace";
pub(crate) const SCOPE_TOPIC: &str = "Topic";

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

#[derive(Clone, Copy, PartialEq)]
pub(crate) enum RegistrationKind {
    Material,
    Stance,
}

impl RegistrationKind {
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
