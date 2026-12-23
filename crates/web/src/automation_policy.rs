// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The automation limit policy, read-only: the deployment's question limit
//! (`IDEAPOT_QUESTION_LIMIT`, the value the server applies when it opens a
//! private AI session). S-12 shows it as four rows of a permission panel and
//! S-03's automatic questions show the same value beside the automatic
//! progress; both read it through the one server function below, never from a
//! session (an administrator may raise a session's own limit).
use dioxus::prelude::*;
#[cfg(feature = "server")]
use ideapot_kernel::Uuid;
use ideapot_wire::AutomationLimitPolicyWire;

use crate::i18n::Msg;
use crate::permission_panel::PanelRow;

#[cfg(feature = "server")]
fn policy_error(
    error: ideapot_application::services::automation_policy::AutomationPolicyError,
) -> ServerFnError {
    use ideapot_application::services::automation_policy::AutomationPolicyError;
    crate::refusal::refused(match error {
        AutomationPolicyError::Unauthenticated | AutomationPolicyError::NotFound => {
            ideapot_wire::MessageCodeWire::NotFound
        }
        AutomationPolicyError::Denied => ideapot_wire::MessageCodeWire::Denied,
        AutomationPolicyError::Storage => ideapot_wire::MessageCodeWire::Unavailable,
    })
}

#[server(endpoint = "read_automation_limit_policy")]
pub async fn read_automation_limit_policy(
    topic_id: String,
) -> Result<AutomationLimitPolicyWire, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| crate::refusal::not_found())?;
    let state = crate::app_state::app_state();
    ideapot_application::services::automation_policy::read_automation_limit_policy(
        state
            .topic_access
            .as_deref()
            .ok_or_else(crate::refusal::unavailable)?,
        &principal,
        topic_id,
        state.ai_question_limit,
    )
    .await
    .map_err(policy_error)
}

/// The value sentence of the limit: the number per session, or that none is
/// set.
pub(crate) fn limit_value(policy: &AutomationLimitPolicyWire) -> Msg {
    policy
        .question_limit
        .map_or(Msg::AutomationLimitUnset, |limit| {
            Msg::AutomationLimitValue { limit }
        })
}

/// S-12's four rows: what the limit applies to, its value, whether a request
/// to an expert spends from it, and who resumes an exhausted session.
pub(crate) fn policy_rows(policy: &AutomationLimitPolicyWire) -> Vec<PanelRow> {
    vec![
        PanelRow::limited(
            Msg::AutomationUnitRow,
            Msg::AutomationUnitValue,
            "settings-automation-unit",
            None,
        ),
        PanelRow::limited(
            Msg::AutomationLimitRow,
            limit_value(policy),
            "settings-automation-limit",
            Some(policy.question_limit),
        ),
        PanelRow::limited(
            Msg::AutomationExpertRow,
            Msg::AutomationExpertValue,
            "settings-automation-expert",
            None,
        ),
        PanelRow::limited(
            Msg::AutomationResumeRow,
            Msg::AutomationResumeValue,
            "settings-automation-resume",
            None,
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::Text;

    fn rows(limit: Option<u32>) -> Vec<(String, String)> {
        policy_rows(&AutomationLimitPolicyWire {
            question_limit: limit,
        })
        .into_iter()
        .map(|row| {
            (
                Text::english().get(row.label).into_owned(),
                Text::english().get(row.value).into_owned(),
            )
        })
        .collect()
    }

    #[test]
    fn four_rows_carry_the_unit_the_value_the_expert_scope_and_the_resume_right() {
        assert_eq!(
            rows(Some(7)),
            vec![
                (
                    "Applies to".to_owned(),
                    "Each member's own private AI session; every model call spends one of it."
                        .to_owned()
                ),
                ("Question limit".to_owned(), "7 per session".to_owned()),
                (
                    "Expert requests".to_owned(),
                    "Included: a request to an expert spends one of the session's questions."
                        .to_owned()
                ),
                (
                    "Resuming".to_owned(),
                    "After an administrator raises the limit, the session's owner resumes it explicitly; nothing resumes by itself."
                        .to_owned()
                ),
            ]
        );
    }

    #[test]
    fn an_unset_value_says_a_session_cannot_be_opened() {
        assert_eq!(
            rows(None)[1],
            (
                "Question limit".to_owned(),
                "Not set: a private AI session cannot be opened.".to_owned()
            )
        );
    }

    #[test]
    fn only_the_value_row_carries_the_limit_and_every_row_has_its_id() {
        let rows = policy_rows(&AutomationLimitPolicyWire {
            question_limit: Some(7),
        });
        assert_eq!(
            rows.iter().map(|row| row.id).collect::<Vec<_>>(),
            vec![
                Some("settings-automation-unit"),
                Some("settings-automation-limit"),
                Some("settings-automation-expert"),
                Some("settings-automation-resume"),
            ]
        );
        assert_eq!(
            rows.iter().map(|row| row.limit).collect::<Vec<_>>(),
            vec![None, Some(Some(7)), None, None]
        );
    }

    #[cfg(feature = "server")]
    #[test]
    fn unauthenticated_and_inaccessible_reads_have_identical_errors() {
        use ideapot_application::services::automation_policy::AutomationPolicyError;
        assert_eq!(
            policy_error(AutomationPolicyError::Unauthenticated),
            policy_error(AutomationPolicyError::NotFound)
        );
    }
}
