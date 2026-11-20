// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Reconsideration of an official version: the "no change needed"
//! confirmation's server function and the lines the official view and the
//! decision area say about a reconsideration. The server's field names and
//! sentences are tied together in [`crate::machine_text::SERVER_FIELD_ERRORS`].
//! The confirmation's form and its frame state are
//! [`crate::impact_forms`]; the records and the decision area's panel are
//! [`crate::reconsideration_records`].
use crate::i18n::{Msg, Text};
use dioxus::prelude::*;
use ideapot_wire::agreement::*;

/// A missing principal is "not found"; the service's error is passed on in its
/// own wording.
#[server]
pub async fn confirm_no_change_needed(
    request: ConfirmNoChangeNeededWire,
) -> Result<NoChangeResultWire, ServerFnError> {
    let principal = crate::workbench::principal()
        .await
        .map_err(|_| ServerFnError::new("not found"))?;
    let ports = crate::command::topic_command_ports()?;
    let receipt = ideapot_application::confirm_no_change_needed(
        &ports,
        &principal,
        ideapot_application::ConfirmNoChangeRequest {
            topic_id: request.topic_id,
            command_id: request.command_id,
            reconsideration: request.reconsideration,
            topic_version: request.topic_version,
            reason: request.reason,
        },
    )
    .await
    .map_err(|error| ServerFnError::new(error.to_string()))?;
    Ok(NoChangeResultWire {
        reconsideration: receipt.reconsideration,
        closed: receipt.closed,
        cursor: receipt.cursor,
    })
}

pub(crate) fn is_open(item: &ReconsiderationWire) -> bool {
    item.status == ReconsiderationStatusWire::Open
}

/// The S-08 and S-02 line for an official version that is not the current
/// agreement because the topic moved on without a recorded cause.
pub(crate) fn not_current_line(
    t: Text,
    official_version: u64,
    agreed_topic_version: u64,
) -> String {
    t.get(Msg::NotCurrentLine {
        v: official_version,
        t: agreed_topic_version,
    })
    .into_owned()
}

/// The S-08 Officialization line for a closed reconsideration; none while open.
pub(crate) fn closed_line(t: Text, item: &ReconsiderationWire) -> Option<String> {
    match item.status {
        ReconsiderationStatusWire::Open => None,
        ReconsiderationStatusWire::NoChangeNeeded => Some(no_change_line(t, item)),
        ReconsiderationStatusWire::Reofficialized => Some(
            t.get(match item.reofficialized_as {
                Some(next) => Msg::ClosedReofficialized {
                    r: item.reconsideration,
                    n: next,
                },
                None => Msg::ClosedReofficializedPlain {
                    r: item.reconsideration,
                },
            })
            .into_owned(),
        ),
    }
}

/// A reconsideration closed because every related member confirmed that no
/// change is needed.
pub(crate) fn no_change_line(t: Text, item: &ReconsiderationWire) -> String {
    t.get(match item.closed_topic_version {
        Some(closed) => Msg::NoChangeClosedAt {
            r: item.reconsideration,
            t: closed,
        },
        None => Msg::OfficialNoChangeClosed {
            r: item.reconsideration,
        },
    })
    .into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn cause(topic_version: u64, opened: bool) -> ReconsiderationCauseWire {
        ReconsiderationCauseWire {
            topic_version,
            text: format!("“Pilot log” changed at Topic v{topic_version}."),
            opened,
        }
    }

    fn confirmation(member: &str, topic_version: u64, counts: bool) -> NoChangeConfirmationWire {
        NoChangeConfirmationWire {
            member: member.into(),
            reason: format!("Mirrored elsewhere by {member}"),
            topic_version,
            confirmed_at_micros: 3_000_000,
            counts,
        }
    }

    fn open(number: u64) -> ReconsiderationWire {
        ReconsiderationWire {
            reconsideration: number,
            official_version: 1,
            agreed_topic_version: 6,
            opened_topic_version: 7,
            opened_at_micros: 2_000_000,
            status: ReconsiderationStatusWire::Open,
            closed_topic_version: None,
            closed_at_micros: None,
            reofficialized_as: None,
            causes: vec![cause(7, true), cause(8, false)],
            confirmations: vec![],
            confirmed: 0,
            required: 2,
            too_few: false,
            viewer_may_confirm: true,
            viewer_confirmed: false,
        }
    }

    fn closed(number: u64, status: ReconsiderationStatusWire) -> ReconsiderationWire {
        ReconsiderationWire {
            status,
            closed_topic_version: Some(8),
            closed_at_micros: Some(4_000_000),
            reofficialized_as: (status == ReconsiderationStatusWire::Reofficialized).then_some(2),
            confirmations: if status == ReconsiderationStatusWire::NoChangeNeeded {
                vec![
                    confirmation("observer", 8, true),
                    confirmation("owner", 8, true),
                ]
            } else {
                vec![]
            },
            confirmed: 2,
            viewer_may_confirm: false,
            ..open(number)
        }
    }

    #[test]
    fn closed_and_not_current_lines_use_the_official_and_topic_versions() {
        let t = Text::english();
        assert_eq!(closed_line(t, &open(1)), None);
        assert_eq!(
            closed_line(t, &closed(1, ReconsiderationStatusWire::NoChangeNeeded)).as_deref(),
            Some("Reconsideration 1 closed at Topic v8: every related member confirmed that no change is needed.")
        );
        assert_eq!(
            closed_line(t, &closed(1, ReconsiderationStatusWire::Reofficialized)).as_deref(),
            Some("Reconsideration 1 closed when the decision was officialized again as official version 2.")
        );
        assert_eq!(
            not_current_line(t, 1, 6),
            "Official version 1 is no longer the current agreement: the topic changed after Topic v6 without a change that opens reconsideration. It stays the official content."
        );
        assert_eq!(
            not_current_line(Text::new(crate::i18n::UiLocale::Ko), 1, 6),
            "공식 버전 1은(는) 더 이상 현재 합의가 아닙니다. 사안 v6 뒤 재논의를 여는 변경 없이 사안이 바뀌었습니다. 공식 내용으로는 남습니다."
        );
    }

    #[test]
    fn closed_lines_localize_both_closures_and_missing_version_facts() {
        let ko = Text::new(crate::i18n::UiLocale::Ko);
        let mut item = closed(1, ReconsiderationStatusWire::Reofficialized);
        assert_eq!(
            closed_line(ko, &item).as_deref(),
            Some("결정을 공식 버전 2(으)로 다시 공식화하여 재논의 1을(를) 닫았습니다.")
        );
        item.reofficialized_as = None;
        assert_eq!(
            closed_line(ko, &item).as_deref(),
            Some("결정을 다시 공식화하여 재논의 1을(를) 닫았습니다.")
        );
        assert_eq!(
            closed_line(Text::english(), &item).as_deref(),
            Some("Reconsideration 1 closed when the decision was officialized again.")
        );
        item.status = ReconsiderationStatusWire::NoChangeNeeded;
        assert_eq!(
            closed_line(ko, &item).as_deref(),
            Some(
                "관련 구성원 모두가 변경 불필요를 확인하여 사안 v8에서 재논의 1을(를) 닫았습니다."
            )
        );
        item.closed_topic_version = None;
        assert_eq!(
            closed_line(ko, &item).as_deref(),
            Some("재논의 1: 관련 구성원 모두가 변경이 필요 없음을 확인했습니다.")
        );
        assert_eq!(
            closed_line(Text::english(), &item).as_deref(),
            Some("Reconsideration 1: every related member confirmed that no change is needed.")
        );
        assert_eq!(closed_line(ko, &open(1)), None);
    }
}
