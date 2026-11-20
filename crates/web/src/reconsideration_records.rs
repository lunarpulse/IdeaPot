// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The read side of a reconsideration of an official version: the shared
//! record list (the decision area's official view and the impact area) and
//! the decision area's panel for the open reconsideration, each in catalog
//! sentences. The "no change needed" confirmation is drawn right after the
//! panel's place on the frame's state
//! ([`crate::impact_forms::NoChangeDisclosure`]), so it outlives the panel.
use crate::i18n::{use_text, Msg, Text};
use crate::workbench::utc;
use dioxus::prelude::*;
use ideapot_wire::agreement::*;

/// The record's state, as its `data-reconsideration-state`.
pub(crate) fn state_attr(status: ReconsiderationStatusWire) -> &'static str {
    match status {
        ReconsiderationStatusWire::Open => "open",
        ReconsiderationStatusWire::NoChangeNeeded => "no_change_needed",
        ReconsiderationStatusWire::Reofficialized => "reofficialized",
    }
}

/// The record's first line: which official version, and whether and how it
/// closed.
pub(crate) fn record_heading(item: &ReconsiderationWire) -> Msg {
    let (reconsideration, official_version) = (item.reconsideration, item.official_version);
    match (
        item.status,
        item.closed_topic_version,
        item.reofficialized_as,
    ) {
        (ReconsiderationStatusWire::Open, _, _) => Msg::ReconsiderationRecordOpen {
            reconsideration,
            official_version,
            opened: item.opened_topic_version,
        },
        (ReconsiderationStatusWire::NoChangeNeeded, Some(closed), _) => {
            Msg::ReconsiderationRecordNoChangeAt {
                reconsideration,
                official_version,
                closed,
            }
        }
        (ReconsiderationStatusWire::NoChangeNeeded, None, _) => {
            Msg::ReconsiderationRecordNoChange {
                reconsideration,
                official_version,
            }
        }
        (ReconsiderationStatusWire::Reofficialized, Some(closed), Some(next)) => {
            Msg::ReconsiderationRecordReofficializedAt {
                reconsideration,
                official_version,
                next,
                closed,
            }
        }
        (ReconsiderationStatusWire::Reofficialized, _, Some(next)) => {
            Msg::ReconsiderationRecordReofficializedAs {
                reconsideration,
                official_version,
                next,
            }
        }
        (ReconsiderationStatusWire::Reofficialized, _, None) => {
            Msg::ReconsiderationRecordReofficialized {
                reconsideration,
                official_version,
            }
        }
    }
}

pub(crate) fn opened_line(item: &ReconsiderationWire, t: &crate::i18n::Text) -> Msg {
    Msg::ReconsiderationOpenedLine {
        agreed: item.agreed_topic_version,
        opened: item.opened_topic_version,
        at: utc(item.opened_at_micros, t),
    }
}

pub(crate) fn cause_line(cause: &ReconsiderationCauseWire) -> Msg {
    let (topic_version, text) = (cause.topic_version, cause.text.clone());
    if cause.opened {
        Msg::CauseOpenedLine {
            topic_version,
            text,
        }
    } else {
        Msg::CauseAddedLine {
            topic_version,
            text,
        }
    }
}

/// `now` is the current topic version; a confirmation at an earlier one does
/// not count.
pub(crate) fn confirmation_line(
    t: Text,
    confirmation: &NoChangeConfirmationWire,
    now: u64,
) -> String {
    let line = t
        .get(Msg::ConfirmationLine {
            member: confirmation.member.clone(),
            reason: confirmation.reason.clone(),
            topic_version: confirmation.topic_version,
            at: utc(confirmation.confirmed_at_micros, &t),
        })
        .into_owned();
    if confirmation.counts {
        line
    } else {
        t.get(Msg::ConfirmationNotCounting { line, now })
            .into_owned()
    }
}

pub(crate) fn tally_line(item: &ReconsiderationWire, now: u64) -> Msg {
    if item.too_few {
        Msg::TallyTooFew
    } else {
        Msg::TallyLine {
            confirmed: item.confirmed,
            required: item.required,
            topic_version: now,
        }
    }
}

/// Reconsiderations, newest first, each with its causes and "no change
/// needed" confirmations. `topic_version` is the current topic version.
#[component]
pub fn ReconsiderationRecords(
    prefix: &'static str,
    items: Vec<ReconsiderationWire>,
    topic_version: u64,
) -> Element {
    let t = use_text();
    rsx! {
        ol { id: "{prefix}-reconsiderations", class: "item-list",
            for item in items.iter() {
                li { key: "{item.reconsideration}", id: "{prefix}-reconsideration-{item.reconsideration}", "data-reconsideration-state": state_attr(item.status),
                    {t.get(record_heading(item)).into_owned()}
                    p { {t.get(opened_line(item, &t)).into_owned()} }
                    h4 { class: "type-label", "{t.get(Msg::CausesHeading)}" }
                    ol { for (index, cause) in item.causes.iter().enumerate() { li { key: "{index}", "data-opened": "{cause.opened}", {t.get(cause_line(cause)).into_owned()} } } }
                    if !item.confirmations.is_empty() {
                        h4 { class: "type-label", "{t.get(Msg::NoChangeNeededHeading)}" }
                        ul { for (index, confirmation) in item.confirmations.iter().enumerate() { li { key: "{index}", "{confirmation_line(t, confirmation, topic_version)}" } } }
                    }
                }
            }
        }
    }
}

/// The decision area's section for the open reconsideration: its causes, the
/// closing rule, the tally and the confirmations, then the viewer's own line
/// when they confirmed or may not (the confirmation itself follows the
/// section, [`crate::impact_forms::NoChangeDisclosure`]). A confirmation that
/// leaves it open lands on the section (`tabindex=-1`).
#[component]
pub(crate) fn ReconsiderationPanel(topic_version: u64, item: ReconsiderationWire) -> Element {
    let t = use_text();
    let reconsideration = item.reconsideration;
    let official_version = item.official_version;
    rsx! {
        section { id: "decision-reconsideration", "aria-labelledby": "decision-reconsideration-heading", class: "stack focus-target", tabindex: "-1",
            h3 { id: "decision-reconsideration-heading", class: "type-label",
                {t.get(Msg::ReconsiderationOpenFor { reconsideration, official_version }).into_owned()}
            }
            p { id: "decision-reconsideration-status",
                {t.get(Msg::ReconsiderationStatusLine { official_version, agreed: item.agreed_topic_version }).into_owned()}
            }
            h4 { class: "type-label", "{t.get(Msg::CausesHeading)}" }
            ol { id: "decision-reconsideration-causes", for (index, cause) in item.causes.iter().enumerate() { li { key: "{index}", "data-opened": "{cause.opened}", {t.get(cause_line(cause)).into_owned()} } } }
            p { id: "decision-reconsideration-closes", {t.get(Msg::ReconsiderationCloses { topic_version }).into_owned()} }
            h4 { class: "type-label", "{t.get(Msg::NoChangeNeededHeading)}" }
            p { id: "decision-no-change-tally", {t.get(tally_line(&item, topic_version)).into_owned()} }
            if !item.confirmations.is_empty() {
                ul { id: "decision-no-change-confirmations", for (index, confirmation) in item.confirmations.iter().enumerate() { li { key: "{index}", "{confirmation_line(t, confirmation, topic_version)}" } } }
            }
            if item.viewer_confirmed {
                p { {t.get(Msg::ViewerConfirmedNoChange { topic_version }).into_owned()} }
            } else if !item.viewer_may_confirm {
                p { "{t.get(Msg::NoChangeOnlyRelated)}" }
            }
        }
    }
}

#[cfg(test)]
mod tests;
