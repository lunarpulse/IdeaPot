// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! S-12's model data-processing approvals: the member-visible read, the
//! server-issued change preview and the shared administrator's write, and the
//! rows the panel draws (the screen is `settings_area`, its forms
//! `data_processing_forms`).
//!
//! The server takes the actor from authentication and decides again on every
//! call: no request carries an approver or a permission claim, and
//! `can_edit` in a read only says whether to draw the controls.
use dioxus::prelude::*;
#[cfg(feature = "server")]
use ideapot_kernel::Uuid;
use ideapot_wire::{
    ApprovalCriteriaWire, DataProcessingApprovalWire, DataProcessingChangeKindWire,
    DataProcessingChangeWire, DataProcessingKeyWire, DataProcessingPreviewWire, DataProcessingWire,
};

use crate::i18n::{Msg, Text};
use crate::permission_panel::PanelRow;

// ── The server functions ───────────────────────────────────────────────────

#[cfg(feature = "server")]
fn policy_error(error: ideapot_application::DataProcessingCommandError) -> ServerFnError {
    use ideapot_application::DataProcessingCommandError;
    ServerFnError::new(match error {
        DataProcessingCommandError::Unauthenticated | DataProcessingCommandError::NotFound => {
            "not found".into()
        }
        DataProcessingCommandError::Denied => "denied".into(),
        DataProcessingCommandError::Conflict => crate::machine_text::DATA_APPROVAL_CONFLICT.into(),
        DataProcessingCommandError::Storage => "unavailable".into(),
        DataProcessingCommandError::Invalid(message) => message,
    })
}

#[cfg(feature = "server")]
fn unavailable() -> ServerFnError {
    ServerFnError::new("unavailable")
}

#[cfg(feature = "server")]
fn command_ports(
    state: &crate::app_state::AppState,
) -> Result<ideapot_application::DataProcessingCommandPorts<'_>, ServerFnError> {
    Ok(ideapot_application::DataProcessingCommandPorts {
        commit: state.topic_commit.as_deref().ok_or_else(unavailable)?,
        ledger: state.ledger_reader.as_ref(),
        access: state.topic_access.as_deref().ok_or_else(unavailable)?,
        reader: state
            .data_processing_read
            .as_deref()
            .ok_or_else(unavailable)?,
        ids: state.id_port.as_ref(),
        clock: state.clock_port.as_ref(),
    })
}

/// The authenticated account; anything else is told as an unknown topic.
#[cfg(feature = "server")]
fn actor_of(principal: &ideapot_application::Principal) -> Result<Uuid, ServerFnError> {
    Uuid::parse_str(&principal.actor.id).map_err(|_| ServerFnError::new("not found"))
}

/// The change a request asks for. The approver or reviser is always the
/// authenticated actor: the request has no field that could name anyone else.
#[cfg(feature = "server")]
pub(crate) fn change_of(
    request: &DataProcessingChangeWire,
    actor: Uuid,
) -> ideapot_application::DataProcessingChange {
    use ideapot_application::{
        ApprovalCriteria, DataProcessingChange, RevokeDataProcessingApproval,
        SetDataProcessingApproval,
    };
    match &request.settings {
        Some(settings) => DataProcessingChange::Set(SetDataProcessingApproval {
            topic_id: request.topic_id,
            provider: request.provider.clone(),
            model_id: settings.model_id.clone(),
            purpose: request.purpose.clone(),
            store_responses: settings.store_responses,
            hosted_tools: settings.hosted_tools.clone(),
            approver_id: actor,
            criteria: ApprovalCriteria {
                training_use_excluded: settings.criteria.training_use_excluded,
                abuse_log_retention_accepted: settings.criteria.abuse_log_retention_accepted,
                abuse_log_note: settings.criteria.abuse_log_note.clone(),
                subprocessors_reviewed_on: settings.criteria.subprocessors_reviewed_on.clone(),
            },
        }),
        None => DataProcessingChange::Revoke(RevokeDataProcessingApproval {
            topic_id: request.topic_id,
            provider: request.provider.clone(),
            purpose: request.purpose.clone(),
            revoked_by: actor,
        }),
    }
}

#[cfg(feature = "server")]
fn approval_wire(
    approval: &ideapot_application::DataProcessingApprovalSet,
) -> DataProcessingApprovalWire {
    DataProcessingApprovalWire {
        provider: approval.provider.clone(),
        purpose: approval.purpose.clone(),
        model_id: approval.model_id.clone(),
        store_responses: approval.store_responses,
        hosted_tools: approval.hosted_tools.clone(),
        criteria: ApprovalCriteriaWire {
            training_use_excluded: approval.criteria.training_use_excluded,
            abuse_log_retention_accepted: approval.criteria.abuse_log_retention_accepted,
            abuse_log_note: approval.criteria.abuse_log_note.clone(),
            subprocessors_reviewed_on: approval.criteria.subprocessors_reviewed_on.clone(),
        },
    }
}

/// The read as a member sees it: each key with its approver and its latest
/// change taken from the key's history (`histories` is in the keys' order).
/// A handle the server does not know stays unnamed; an account id is never
/// sent.
#[cfg(feature = "server")]
pub(crate) fn view_wire(
    view: &ideapot_application::DataProcessingView,
    histories: &[Vec<ideapot_application::RecordedDomainEvent>],
    handles: &std::collections::BTreeMap<Uuid, String>,
) -> DataProcessingWire {
    use ideapot_application::DomainEvent;
    let keys = view
        .keys
        .iter()
        .zip(histories)
        .map(|(key, history)| {
            let approved_at_micros = history
                .iter()
                .rev()
                .find(|recorded| {
                    matches!(recorded.event, DomainEvent::DataProcessingApprovalSet(_))
                })
                .map(|recorded| recorded.header.recorded_at);
            let last_change = history.last().map(|last| {
                let previous = history
                    .len()
                    .checked_sub(2)
                    .map(|index| &history[index].event);
                let kind = match (&last.event, previous) {
                    (DomainEvent::DataProcessingApprovalRevoked(_), _) => {
                        DataProcessingChangeKindWire::Withdrawn
                    }
                    (_, Some(DomainEvent::DataProcessingApprovalSet(_))) => {
                        DataProcessingChangeKindWire::Replaced
                    }
                    (_, Some(_)) => DataProcessingChangeKindWire::Approved,
                    // The first recorded change of a key carried over from
                    // the earlier list replaces that approval.
                    (_, None) if key.version > 1 => DataProcessingChangeKindWire::Replaced,
                    (_, None) => DataProcessingChangeKindWire::Approved,
                };
                ideapot_wire::DataProcessingChangeLineWire {
                    kind,
                    by_handle: Uuid::parse_str(&last.header.actor.id)
                        .ok()
                        .and_then(|id| handles.get(&id).cloned()),
                    at_micros: last.header.recorded_at,
                }
            });
            DataProcessingKeyWire {
                approval: approval_wire(&key.approval),
                version: key.version,
                withdrawn: key.revoked_by.is_some(),
                approver_handle: handles.get(&key.approval.approver_id).cloned(),
                approved_at_micros,
                last_change,
            }
        })
        .collect();
    DataProcessingWire {
        keys,
        can_edit: view.can_edit,
    }
}

#[cfg(feature = "server")]
pub(crate) fn preview_wire(
    preview: ideapot_application::DataProcessingPreview,
) -> DataProcessingPreviewWire {
    DataProcessingPreviewWire {
        version: preview.version,
        before: preview.before.as_ref().map(approval_wire),
        after: preview.after.as_ref().map(approval_wire),
    }
}

#[server(endpoint = "read_data_processing_policy")]
pub async fn read_data_processing_policy(
    topic_id: String,
) -> Result<DataProcessingWire, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let topic_id = Uuid::parse_str(&topic_id).map_err(|_| ServerFnError::new("not found"))?;
    let state = crate::app_state::app_state();
    let ports = command_ports(state)?;
    let view = ideapot_application::read_data_processing(ports, &principal, topic_id)
        .await
        .map_err(policy_error)?;
    let mut histories = Vec::with_capacity(view.keys.len());
    for key in &view.keys {
        histories.push(
            ports
                .reader
                .data_processing_history(topic_id, &key.approval.provider, &key.approval.purpose)
                .await
                .map_err(|error| policy_error(error.into()))?,
        );
    }
    // The read above proved membership; the handles are those of the topic's
    // members and of whoever recorded a fact of the topic. A key whose
    // approver is none of them names nobody.
    let handles = match state.workbench_read.as_deref() {
        Some(reader) => reader
            .workbench_snapshot(topic_id)
            .await
            .ok()
            .flatten()
            .map(|snapshot| snapshot.handles)
            .unwrap_or_default(),
        None => Default::default(),
    };
    Ok(view_wire(&view, &histories, &handles))
}

/// What `request` would replace and produce, with the key version the write
/// must carry. Records nothing; needs the authority of the write itself.
#[server(endpoint = "preview_data_processing_change")]
pub async fn preview_data_processing_change(
    request: DataProcessingChangeWire,
) -> Result<DataProcessingPreviewWire, ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let actor = actor_of(&principal)?;
    let state = crate::app_state::app_state();
    let preview = ideapot_application::preview_data_processing(
        command_ports(state)?,
        &principal,
        change_of(&request, actor),
    )
    .await
    .map_err(policy_error)?;
    Ok(preview_wire(preview))
}

#[server(endpoint = "apply_data_processing_change")]
pub async fn apply_data_processing_change(
    request: DataProcessingChangeWire,
) -> Result<(), ServerFnError> {
    let principal = crate::workbench::principal().await?;
    let actor = actor_of(&principal)?;
    let state = crate::app_state::app_state();
    let ports = command_ports(state)?;
    match change_of(&request, actor) {
        ideapot_application::DataProcessingChange::Set(command) => {
            ideapot_application::set_data_processing_approval(
                ports,
                &principal,
                command,
                request.expected_version,
                request.command_id,
            )
            .await
        }
        ideapot_application::DataProcessingChange::Revoke(command) => {
            ideapot_application::revoke_data_processing_approval(
                ports,
                &principal,
                command,
                request.expected_version,
                request.command_id,
            )
            .await
        }
    }
    .map_err(policy_error)
}

// ── The rows ───────────────────────────────────────────────────────────────

/// The panel's first row: who can change approvals.
pub(crate) fn who_row(can_edit: bool) -> PanelRow {
    PanelRow::new(
        Msg::DataApprovalWhoRow,
        if can_edit {
            Msg::DataApprovalCanEdit
        } else {
            Msg::DataApprovalOnlyAdmins
        },
    )
}

/// The criteria rows: one "no criteria recorded" line for an approval made
/// without them, the three criteria otherwise.
fn criteria_rows(criteria: &ApprovalCriteriaWire) -> Vec<PanelRow> {
    if *criteria == ApprovalCriteriaWire::default() {
        return vec![PanelRow::new(
            Msg::DataApprovalCriteriaRow,
            Msg::DataApprovalCriteriaNone,
        )];
    }
    let training = if criteria.training_use_excluded == Some(true) {
        Msg::DataApprovalTrainingExcluded
    } else {
        Msg::DataApprovalNotRecorded
    };
    let abuse = match (
        criteria.abuse_log_retention_accepted,
        criteria.abuse_log_note.as_deref(),
    ) {
        (Some(true), Some(note)) if !note.trim().is_empty() => Msg::DataApprovalAbuseAccepted {
            note: note.to_owned(),
        },
        (Some(true), _) => Msg::DataApprovalAbuseAcceptedNoNote,
        _ => Msg::DataApprovalNotRecorded,
    };
    let subprocessors = match criteria.subprocessors_reviewed_on.as_deref() {
        Some(date) => Msg::DataApprovalSubprocessorsOn {
            date: date.to_owned(),
        },
        None => Msg::DataApprovalNotRecorded,
    };
    vec![
        PanelRow::new(Msg::DataApprovalTrainingRow, training),
        PanelRow::new(Msg::DataApprovalAbuseRow, abuse),
        PanelRow::new(Msg::DataApprovalSubprocessorsRow, subprocessors),
    ]
}

/// What an approval allows: provider, model, purpose, response storage, hosted
/// tools and the recorded criteria. The preview draws it on both sides.
pub(crate) fn approval_rows(approval: &DataProcessingApprovalWire) -> Vec<PanelRow> {
    let tools = if approval.hosted_tools.is_empty() {
        Msg::DataApprovalToolsNone
    } else {
        Msg::DataApprovalToolsListed {
            tools: approval.hosted_tools.join(", "),
        }
    };
    let mut rows = vec![
        PanelRow::new(
            Msg::DataApprovalProviderRow,
            Msg::DataApprovalProviderValue {
                provider: approval.provider.clone(),
            },
        ),
        PanelRow::new(
            Msg::DataApprovalModelRow,
            Msg::DataApprovalModelValue {
                model: approval.model_id.clone(),
            },
        ),
        PanelRow::new(
            Msg::DataApprovalPurposeRow,
            Msg::DataApprovalPurposeValue {
                purpose: approval.purpose.clone(),
            },
        ),
        PanelRow::new(
            Msg::DataApprovalStoreRow,
            if approval.store_responses {
                Msg::DataApprovalStoreOn
            } else {
                Msg::DataApprovalStoreOff
            },
        ),
        PanelRow::new(Msg::DataApprovalToolsRow, tools),
    ];
    rows.extend(criteria_rows(&approval.criteria));
    rows
}

/// The key's latest change as one line.
fn history_value(t: Text, key: &DataProcessingKeyWire) -> Msg {
    let Some(line) = &key.last_change else {
        return Msg::DataApprovalHistoryNone;
    };
    let handle = line
        .by_handle
        .clone()
        .unwrap_or_else(|| t.get(Msg::DataApprovalOperator).into_owned());
    let at = crate::workbench::utc(line.at_micros, &t);
    match line.kind {
        DataProcessingChangeKindWire::Approved => Msg::DataApprovalChangeApproved { handle, at },
        DataProcessingChangeKindWire::Replaced => Msg::DataApprovalChangeReplaced { handle, at },
        DataProcessingChangeKindWire::Withdrawn => Msg::DataApprovalChangeWithdrawn { handle, at },
    }
}

/// One key's rows: whether it is in force, what it allows, who approved it
/// and when, its version, the criteria and its latest change.
pub(crate) fn key_rows(t: Text, key: &DataProcessingKeyWire) -> Vec<PanelRow> {
    let mut rows = vec![PanelRow::new(
        Msg::DataApprovalStateRow,
        if key.withdrawn {
            Msg::DataApprovalWithdrawnState
        } else {
            Msg::DataApprovalInForceState
        },
    )];
    rows.extend(approval_rows(&key.approval));
    let handle = key
        .approver_handle
        .clone()
        .unwrap_or_else(|| t.get(Msg::DataApprovalOperator).into_owned());
    let approver = match key.approved_at_micros {
        Some(at) => Msg::DataApprovalApprovedBy {
            handle,
            at: crate::workbench::utc(at, &t),
        },
        None => Msg::DataApprovalApprovedByOnly { handle },
    };
    rows.push(PanelRow::new(Msg::DataApprovalApproverRow, approver));
    rows.push(PanelRow::new(
        Msg::DataApprovalVersionRow,
        Msg::DataApprovalVersionValue(key.version),
    ));
    rows.push(PanelRow::new(
        Msg::DataApprovalHistoryRow,
        history_value(t, key),
    ));
    rows
}

#[cfg(test)]
mod tests {
    use super::*;
    use ideapot_wire::{DataProcessingChangeLineWire, UiLocale};

    fn approval(criteria: ApprovalCriteriaWire) -> DataProcessingApprovalWire {
        DataProcessingApprovalWire {
            provider: "openai".into(),
            purpose: "demo".into(),
            model_id: "model-1".into(),
            store_responses: false,
            hosted_tools: Vec::new(),
            criteria,
        }
    }

    fn key(criteria: ApprovalCriteriaWire, withdrawn: bool) -> DataProcessingKeyWire {
        DataProcessingKeyWire {
            approval: approval(criteria),
            version: 2,
            withdrawn,
            approver_handle: Some("jimin".into()),
            approved_at_micros: Some(0),
            last_change: Some(DataProcessingChangeLineWire {
                kind: DataProcessingChangeKindWire::Replaced,
                by_handle: Some("jimin".into()),
                at_micros: 0,
            }),
        }
    }

    fn texts(t: Text, rows: &[PanelRow]) -> Vec<(String, String)> {
        rows.iter()
            .map(|row| {
                (
                    t.get(row.label.clone()).into_owned(),
                    t.get(row.value.clone()).into_owned(),
                )
            })
            .collect()
    }

    #[test]
    fn an_approval_without_criteria_says_none_are_recorded() {
        let t = Text::new(UiLocale::En);
        let rows = texts(
            t,
            &key_rows(t, &key(ApprovalCriteriaWire::default(), false)),
        );
        assert!(rows
            .iter()
            .any(|(label, value)| label == "Criteria" && value == "No criteria recorded"));
        assert!(!rows.iter().any(|(label, _)| label == "Training use"));
    }

    #[test]
    fn recorded_criteria_show_the_three_statements() {
        let t = Text::new(UiLocale::En);
        let criteria = ApprovalCriteriaWire {
            training_use_excluded: Some(true),
            abuse_log_retention_accepted: Some(true),
            abuse_log_note: Some("Legal holds only.".into()),
            subprocessors_reviewed_on: Some("2026-12-07".into()),
        };
        let rows = texts(t, &key_rows(t, &key(criteria, false)));
        let value_of = |label: &str| {
            rows.iter()
                .find(|(row, _)| row == label)
                .map(|(_, value)| value.clone())
                .unwrap_or_default()
        };
        assert!(value_of("Training use").contains("does not train"));
        assert!(value_of("Abuse log (30 days)").contains("Legal holds only."));
        assert!(value_of("Subprocessors").contains("2026-12-07"));
    }

    #[test]
    fn a_withdrawn_key_says_nothing_is_sent_and_a_key_in_force_says_so() {
        let t = Text::new(UiLocale::En);
        let withdrawn = texts(t, &key_rows(t, &key(ApprovalCriteriaWire::default(), true)));
        let in_force = texts(
            t,
            &key_rows(t, &key(ApprovalCriteriaWire::default(), false)),
        );
        assert_eq!(withdrawn[0].0, "State");
        assert!(withdrawn[0].1.starts_with("Withdrawn"));
        assert_eq!(in_force[0].1, "In force");
    }

    #[test]
    fn the_history_line_names_who_and_what_without_an_account_id() {
        let t = Text::new(UiLocale::En);
        let mut with_line = key(ApprovalCriteriaWire::default(), false);
        let rows = texts(t, &key_rows(t, &with_line));
        let line = rows
            .iter()
            .find(|(label, _)| label == "Last change")
            .expect("history row");
        assert!(line.1.contains("Replaced by jimin"), "{}", line.1);
        with_line.last_change = None;
        with_line.approver_handle = None;
        let rows = texts(t, &key_rows(t, &with_line));
        assert!(rows
            .iter()
            .any(|(label, value)| label == "Approved by" && value.starts_with("An operator")));
        assert!(rows
            .iter()
            .any(|(label, value)| label == "Last change" && value.contains("No change")));
    }

    #[test]
    fn the_two_locales_say_the_panel_rows() {
        let en = Text::new(UiLocale::En);
        let ko = Text::new(UiLocale::Ko);
        let key = key(ApprovalCriteriaWire::default(), false);
        let english = texts(en, &key_rows(en, &key));
        let korean = texts(ko, &key_rows(ko, &key));
        assert_eq!(english.len(), korean.len());
        assert!(korean.iter().any(|(label, _)| label == "승인 기준"));
    }

    #[cfg(feature = "server")]
    #[test]
    fn the_provider_and_purpose_tokens_equal_the_applications() {
        assert_eq!(
            crate::machine_text::DATA_APPROVAL_PROVIDER,
            ideapot_application::MODEL_PROVIDER
        );
        assert_eq!(
            crate::machine_text::DATA_APPROVAL_PURPOSE,
            ideapot_application::MODEL_PURPOSE
        );
    }

    #[cfg(feature = "server")]
    #[test]
    fn the_server_binds_the_approver_to_the_actor_and_tells_refusals_alike() {
        use ideapot_application::{DataProcessingChange, DataProcessingCommandError as Error};
        let actor = Uuid::from_u128(7);
        let request = DataProcessingChangeWire {
            command_id: Uuid::from_u128(1),
            topic_id: Uuid::from_u128(2),
            provider: "openai".into(),
            purpose: "demo".into(),
            settings: Some(ideapot_wire::ApprovalSettingsWire {
                model_id: "model-1".into(),
                store_responses: false,
                hosted_tools: Vec::new(),
                criteria: ApprovalCriteriaWire::default(),
            }),
            expected_version: 0,
        };
        match change_of(&request, actor) {
            DataProcessingChange::Set(command) => assert_eq!(command.approver_id, actor),
            DataProcessingChange::Revoke(_) => panic!("a set"),
        }
        let withdrawal = DataProcessingChangeWire {
            settings: None,
            ..request
        };
        match change_of(&withdrawal, actor) {
            DataProcessingChange::Revoke(command) => assert_eq!(command.revoked_by, actor),
            DataProcessingChange::Set(_) => panic!("a withdrawal"),
        }
        assert_eq!(
            policy_error(Error::Unauthenticated).to_string(),
            policy_error(Error::NotFound).to_string()
        );
        assert_eq!(
            policy_error(Error::Conflict).to_string(),
            policy_error(Error::Conflict).to_string()
        );
    }
}
