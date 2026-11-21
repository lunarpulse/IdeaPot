//! The context-summary: the server's deterministic summary of the content the
//! viewer may access, shown first on the overview, evidence and claims,
//! understanding and decision screens. Every section and item the server made
//! is shown in its order and its words; nothing is filtered, and each item's
//! claim links go to the claim's record. The server's sentences (section
//! headings, items) are shown as they are.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_wire::workbench::TopicWorkbenchWire;

use crate::claim_record::claim_title;
use crate::controls::EmptyState;
use crate::i18n::{use_text, Msg};
use crate::topic_links::TopicLink;
use crate::workspace_nav::Area;

/// `current` is the screen the summary is on, which decides where a claim link
/// goes. `related_members` adds the related members and the participation and
/// sharing links (the overview only).
#[component]
pub(crate) fn ContextSummary(
    data: Rc<TopicWorkbenchWire>,
    current: Area,
    related_members: bool,
    /// Whether, when every section between the purpose and the next actions
    /// is empty, the summary says so in one line (a screen that says so
    /// itself leaves it out).
    #[props(default = true)]
    empty_line: bool,
) -> Element {
    let t = use_text();
    let topic = data.topic_id.to_string();
    // The first section is the purpose and the last the next actions, both
    // always present; when every section between them is empty they are
    // replaced by one empty state instead of one "none" each.
    let last = data.summary.len().saturating_sub(1);
    let nothing_between = data
        .summary
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != 0 && *index != last)
        .all(|(_, section)| section.items.is_empty());
    rsx! {
        section {
            class: "context-summary section stack",
            "data-component": "context-summary",
            "aria-labelledby": "context-summary-heading",
            h2 { id: "context-summary-heading", class: "type-heading", "{t.get(Msg::ContextSummaryHeading)}" }
            p { class: "type-meta", "{t.get(Msg::ContextSummaryNote)}" }
            for (index , section) in data.summary.iter().enumerate() {
                if !(nothing_between && index != 0 && index != last) {
                    div { key: "{index}", class: "context-summary__section",
                        h3 { class: "type-heading", "{section.heading}" }
                        if section.items.is_empty() {
                            EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
                        }
                        for item in &section.items {
                            p { "{item.text}" }
                            for claim_id in &item.claim_ids {
                                TopicLink {
                                    topic_id: topic.clone(),
                                    anchor: crate::form::record_anchor("claim", claim_id),
                                    current,
                                    "{t.get(Msg::ViewClaim(claim_title(t, &data.claims, *claim_id)))}"
                                }
                            }
                        }
                    }
                }
            }
            if nothing_between && empty_line {
                EmptyState {
                    text: if data.claims.is_empty() && data.invariants.is_empty() && data.relations.is_empty() && data.materials.is_empty() {
                        t.get(Msg::EvidenceEmpty).into_owned()
                    } else {
                        t.get(Msg::SummaryEmpty).into_owned()
                    },
                }
            }
            if related_members {
                RelatedMembers { data: data.clone() }
            }
        }
    }
}

/// The members related to the topic, with the way to object to the scope and
/// the sharing settings of the topic.
#[component]
fn RelatedMembers(data: Rc<TopicWorkbenchWire>) -> Element {
    let t = use_text();
    rsx! {
        div { class: "context-summary__section",
            h3 { class: "type-heading", "{t.get(Msg::RelatedMembersHeading)}" }
            if data.related_members.is_empty() {
                EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
            }
            for (member , anchor) in crate::workbench::related_anchors(&data.related_members) {
                p { key: "{anchor}", id: "{anchor}", tabindex: "-1",
                    {t.get(Msg::RelatedMember { handle: member.handle.clone(), reason: member.reason.clone() }).into_owned()}
                }
            }
            // A router move, not a document load: the shell keeps the topic list it has read, so its context header (the page's one h1) stays.
            crate::topic_links::InAppLink {
                id: "participation-scope-link".to_owned(),
                class: "link-control".to_owned(),
                href: crate::scope_objection::scope_href(data.topic_id),
                "{t.get(Msg::ScopeObjectionLink)}"
            }
            crate::topic_links::InAppLink {
                id: "sharing-settings-link".to_owned(),
                class: "link-control".to_owned(),
                href: format!("/topics/{}/sharing-settings", data.topic_id),
                "{t.get(Msg::AreaSharingSettings)}"
            }
        }
    }
}
