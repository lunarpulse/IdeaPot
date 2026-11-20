// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The participation scope section of the impact area: the current related
//! members with their participation reasons, then the participation
//! objections of topic members who are not related members, each with its
//! status, its required parties or the judgments that decided it.
//!
//! An objection is accepted or rejected only when the topic owner, the
//! objector and every related member state the same judgment; otherwise it
//! stays unresolved and the participation scope does not change. Each
//! objection is `li#impact-scope-objection-{n}` (`tabindex=-1`), named by its
//! public number only. The two commands' forms ([`crate::impact_forms`])
//! stand in their places on the topic frame's state: the objection after the
//! related members, a judgment at the end of its objection.
use crate::form::LandingReads;
use crate::i18n::{use_text, Msg, Text};
use crate::impact_forms::{JudgeObjectionForm, RaiseObjectionForm};
use crate::workbench::utc;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::scope_objection::*;

// ── Wording ────────────────────────────────────────────────────────────────

pub(crate) fn status_attr(status: ScopeObjectionStatusWire) -> &'static str {
    match status {
        ScopeObjectionStatusWire::Reviewing => "reviewing",
        ScopeObjectionStatusWire::Unresolved => "unresolved",
        ScopeObjectionStatusWire::Accepted => "accepted",
        ScopeObjectionStatusWire::Rejected => "rejected",
        ScopeObjectionStatusWire::Superseded => "superseded",
    }
}

/// Reviewing or unresolved: judgments are still taken.
pub(crate) fn is_open(objection: &ScopeObjectionWire) -> bool {
    matches!(
        objection.status,
        ScopeObjectionStatusWire::Reviewing | ScopeObjectionStatusWire::Unresolved
    )
}

pub(crate) fn judgment_text(judgment: ScopeJudgmentWire) -> Msg {
    match judgment {
        ScopeJudgmentWire::Accept => Msg::ScopeAccept,
        ScopeJudgmentWire::Reject => Msg::ScopeReject,
    }
}

/// The radio value of a judgment; the same snake_case string as on the wire.
pub(crate) fn judgment_value(judgment: ScopeJudgmentWire) -> &'static str {
    match judgment {
        ScopeJudgmentWire::Accept => "accept",
        ScopeJudgmentWire::Reject => "reject",
    }
}

pub(crate) fn status_text(objection: &ScopeObjectionWire) -> Msg {
    let objector = objection.objector.clone();
    match objection.status {
        ScopeObjectionStatusWire::Reviewing => Msg::ScopeReviewing { objector },
        ScopeObjectionStatusWire::Unresolved => match objection.pending {
            Some(ScopePendingWire::Differ) => Msg::ScopeUnresolvedDiffer,
            Some(ScopePendingWire::OwnerNotMember) => Msg::ScopeUnresolvedOwnerNotMember,
            Some(ScopePendingWire::ObjectorNotMember) => Msg::ScopeUnresolvedObjectorNotMember,
            Some(ScopePendingWire::TooFewParties) => Msg::ScopeUnresolvedTooFew,
            Some(ScopePendingWire::PartiesChanged) => Msg::ScopeUnresolvedPartiesChanged,
            Some(ScopePendingWire::Missing) | None => Msg::ScopeUnresolvedMissing {
                stated: objection.stated,
                required: objection.required,
            },
        },
        ScopeObjectionStatusWire::Accepted => match &objection.resolution {
            Some(resolution) => {
                let topic_version = resolution.topic_version;
                Msg::ScopeAcceptedAt {
                    topic_version,
                    objector,
                    related_from: resolution
                        .related_from_topic_version
                        .unwrap_or_else(|| topic_version.saturating_add(2)),
                }
            }
            None => Msg::ScopeAccepted { objector },
        },
        ScopeObjectionStatusWire::Rejected => match &objection.resolution {
            Some(resolution) => Msg::ScopeRejectedAt {
                topic_version: resolution.topic_version,
            },
            None => Msg::ScopeRejected,
        },
        ScopeObjectionStatusWire::Superseded => Msg::ScopeSuperseded { objector },
    }
}

fn statement_detail(t: Text, statement: &ScopeStatementWire) -> String {
    t.get(Msg::ScopeStatementDetail {
        judgment: t.get(judgment_text(statement.judgment)).into_owned(),
        reason: statement.reason.clone(),
        topic_version: statement.topic_version,
        at: utc(statement.stated_at_micros, &t),
    })
    .into_owned()
}

pub(crate) fn party_line(t: Text, party: &ScopePartyWire) -> String {
    let roles: Vec<String> = [
        (party.owner, Msg::RoleTopicOwner),
        (party.objector, Msg::RoleObjector),
        (party.related, Msg::RoleRelatedMember),
    ]
    .into_iter()
    .filter_map(|(has, role)| has.then(|| t.get(role).into_owned()))
    .collect();
    let head = if roles.is_empty() {
        party.handle.clone()
    } else {
        t.get(Msg::ScopePartyHead {
            handle: party.handle.clone(),
            roles: roles.join(", "),
        })
        .into_owned()
    };
    let line = match &party.judgment {
        Some(statement) => Msg::ScopePartyStated {
            head,
            detail: statement_detail(t, statement),
        },
        None => Msg::ScopePartyNotStated { head },
    };
    t.get(line).into_owned()
}

fn decided_line(t: Text, statement: &ScopeStatementWire) -> Msg {
    Msg::ScopeDecidedLine {
        party: statement.party.clone(),
        judgment: t.get(judgment_text(statement.judgment)).into_owned(),
        reason: statement.reason.clone(),
        topic_version: statement.topic_version,
        at: utc(statement.stated_at_micros, &t),
    }
}

// ── Components ─────────────────────────────────────────────────────────────

/// `section#impact-scope` of the impact area, after the current decision
/// state and before the change rows; always present, whatever the rows.
/// `reads` are what a confirmed objection or judgment lands in.
#[component]
pub(crate) fn ScopeSection(
    topic_id: Uuid,
    scope: ParticipationScopeWire,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    rsx! {
        section { id: "impact-scope", "aria-labelledby": "impact-scope-heading", class: "section stack",
            h2 { id: "impact-scope-heading", class: "type-heading", "{t.get(Msg::ScopeHeading)}" }
            p { id: "impact-scope-rule", "{t.get(Msg::ScopeRule)}" }
            h3 { class: "type-label", "{t.get(Msg::ScopeRelatedHeading)}" }
            if scope.related.is_empty() {
                p { "{t.get(Msg::ScopeNoRelated)}" }
            } else {
                ul { id: "impact-scope-related",
                    for member in scope.related.iter() { li { key: "{member.handle}", class: "pre-wrap", "{member.handle}: {member.reason}" } }
                }
            }
            if let Some(n) = scope.viewer_open_objection {
                p { id: "scope-objection-open", {t.get(Msg::ScopeOwnObjectionOpen { number: n }).into_owned()} }
            }
            RaiseObjectionForm {
                topic_id,
                allowed: scope.viewer_may_raise && scope.viewer_open_objection.is_none(),
                reads: reads.clone(),
                reload_generation,
            }
            h3 { class: "type-label", "{t.get(Msg::ScopeObjectionsHeading)}" }
            if scope.objections.is_empty() {
                p { id: "impact-scope-none", "{t.get(Msg::ScopeNoObjections)}" }
            } else {
                ol { id: "impact-scope-objections", class: "item-list", "aria-label": "{t.get(Msg::ScopeObjectionsHeading)}",
                    for objection in scope.objections.iter() {
                        ObjectionRecord { key: "{objection.objection}", topic_id, objection: objection.clone(), reads: reads.clone(), reload_generation }
                    }
                }
            }
        }
    }
}

/// One objection: who raised it, how the decision affects them and why they
/// should take part, its status, and its required parties or the judgments
/// that decided it; then, while it is open, the line for a member who does
/// not judge it, and its judgment form in its place.
#[component]
pub(crate) fn ObjectionRecord(
    topic_id: Uuid,
    objection: ScopeObjectionWire,
    reads: LandingReads,
    reload_generation: u64,
) -> Element {
    let t = use_text();
    let n = objection.objection;
    let objector = objection.objector.clone();
    let id = format!("impact-scope-objection-{n}");
    rsx! {
        li { id: "{id}", "data-objection-status": status_attr(objection.status), class: "objection-record", tabindex: "-1",
            h4 { class: "type-label", {t.get(Msg::ScopeObjectionTitle { number: n, objector: objector.clone() }).into_owned()} }
            p {
                {t.get(Msg::ScopeRaisedAt { topic_version: objection.raised_topic_version, at: utc(objection.raised_at_micros, &t) }).into_owned()}
            }
            p { id: "{id}-impact", class: "pre-wrap",
                {t.get(Msg::ScopeObjectionImpact { objector: objector.clone(), impact: objection.impact.clone() }).into_owned()}
            }
            p { id: "{id}-reason", class: "pre-wrap",
                {t.get(Msg::ScopeObjectionReason { objector: objector.clone(), reason: objection.reason.clone() }).into_owned()}
            }
            p { id: "{id}-status", {t.get(status_text(&objection)).into_owned()} }
            if let Some(resolution) = &objection.resolution {
                div { id: "{id}-resolution",
                    h5 { class: "type-label", "{t.get(Msg::ScopeDecidedHeading)}" }
                    ul { for (index, statement) in resolution.judgments.iter().enumerate() { li { key: "{index}", class: "pre-wrap", {t.get(decided_line(t, statement)).into_owned()} } } }
                }
            } else {
                h5 { class: "type-label", "{t.get(Msg::ScopePartiesHeading)}" }
                // Former members share one name, so rows are keyed by position.
                ul { id: "{id}-parties",
                    for (index, party) in objection.parties.iter().enumerate() { li { key: "{index}", class: "pre-wrap", "{party_line(t, party)}" } }
                }
            }
            if is_open(&objection) && !objection.viewer_may_judge {
                p { id: "{id}-not-party", "{t.get(Msg::ScopeNotParty)}" }
            }
            JudgeObjectionForm { topic_id, objection: objection.clone(), reads, reload_generation }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests;
