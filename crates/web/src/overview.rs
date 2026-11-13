//! The topic overview (`/topic/:id`): the next step first, then the current
//! context, the rest of what needs the person's attention, and the state of
//! each area. It has no forms. Client relay, incoming expert requests and the
//! executions still stand under it until their screens take them over.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_wire::workbench::TopicWorkbenchWire;

use crate::attention::{use_attention, AttentionFirstItem, AttentionSection, AttentionState};
use crate::context_header::{ContentView, TopicContext};
use crate::context_summary::ContextSummary;
use crate::i18n::{use_text, Msg};
use crate::routes::Route;
use crate::topic_frame::{use_hydrated, AreaPending, TopicFrameState};
use crate::workspace_nav::Area;

/// The overview screen of the frame's topic.
#[component]
pub(crate) fn Overview(id: String) -> Element {
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    let attention = use_attention(Some(id.clone()));
    // A document load or a router move to an address with a fragment.
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let Some(snapshot) = state.workbench.snapshot() else {
        return rsx! { AreaPending {} };
    };
    rsx! {
        OverviewView {
            topic_id: id,
            data: snapshot.data.clone(),
            cursor: snapshot.cursor.clone(),
            official: (context.view)() == ContentView::Official,
            hydrated: hydrated(),
            attention,
            detail_request: state.detail_request,
        }
    }
}

/// What the overview shows for one workbench read and one attention read.
#[component]
pub(crate) fn OverviewView(
    topic_id: String,
    data: Rc<TopicWorkbenchWire>,
    cursor: String,
    official: bool,
    hydrated: bool,
    attention: AttentionState,
    detail_request: Signal<Option<crate::topic_frame::DetailRequest>>,
) -> Element {
    let id = topic_id;
    rsx! {
        section {
            class: "section stack",
            "data-area": "overview",
            "data-hydrated": "{hydrated}",
            "data-reflected-cursor": "{cursor}",
            if !attention.hidden {
                NextStep { topic_id: id.clone(), attention: attention.clone() }
            }
            if official {
                crate::official::OfficialContent {
                    key: "official-{id}",
                    topic_id: id.clone(),
                    points: crate::official::open_points(&data),
                    detail_request,
                }
            }
            div { hidden: official,
                ContextSummary { data: data.clone(), current: Area::Overview, related_members: true }
            }
            if !attention.hidden {
                AttentionSection {
                    home: false,
                    list: attention.list.clone(),
                    failed: attention.failed,
                    announcement: attention.announcement.clone(),
                    onretry: move |_| attention.retry.call(()),
                    oncommitted: move |_| attention.committed.call(()),
                    skip_first: true,
                }
            }
            AreaStatus { data }
            crate::client_relay::ClientRelaySummary { key: "client-relay-summary-{id}", topic_id: id.clone() }
            crate::expert_request::IncomingExpertRequests { key: "incoming-expert-requests-{id}", topic_id: id.clone() }
            // Executions were part of the exploration content: hidden (not
            // unmounted) in the official view.
            div { hidden: official,
                crate::execution::Executions { key: "executions-{id}", topic_id: id.clone() }
            }
        }
    }
}

/// The first thing that needs the person's attention, as guidance rather than
/// an order: every area and every allowed action stays available.
#[component]
fn NextStep(topic_id: String, attention: AttentionState) -> Element {
    let t = use_text();
    let first = attention.list.as_ref().and_then(|list| {
        list.items
            .first()
            .map(|item| (list.scope_topic_id, item.clone()))
    });
    rsx! {
        section {
            class: "next-step section stack",
            "data-component": "next-step",
            "aria-labelledby": "next-step-heading",
            h2 { id: "next-step-heading", class: "type-heading", "{t.get(Msg::NextStepHeading)}" }
            match first {
                Some((scope, item)) => rsx! {
                    AttentionFirstItem {
                        key: "{topic_id}-{item.item_key}",
                        scope,
                        item,
                        oncommitted: move |_| attention.committed.call(()),
                    }
                    p { class: "type-meta", "{t.get(Msg::OverviewGuidance)}" }
                },
                None if attention.list.is_some() => rsx! {
                    p { "{t.get(Msg::NextStepNone)}" }
                },
                None if attention.failed => rsx! {},
                None => rsx! {
                    p { role: "status", "{t.get(Msg::AttentionLoading)}" }
                },
            }
        }
    }
}

/// The state of each area, and the way into it.
#[component]
fn AreaStatus(data: Rc<TopicWorkbenchWire>) -> Element {
    let t = use_text();
    let topic = data.topic_id.to_string();
    rsx! {
        section {
            class: "context-summary section stack",
            "data-component": "area-status",
            "aria-labelledby": "area-status-heading",
            h2 { id: "area-status-heading", class: "type-heading", "{t.get(Msg::AreaStatusHeading)}" }
            ul { class: "area-status",
                li {
                    span {
                        {t.get(Msg::AreaStatusEvidence { materials: data.materials.len(), claims: data.claims.len(), inaccessible: data.inaccessible_evidence_count }).into_owned()}
                    }
                    AreaOpenLink { topic_id: topic.clone(), area: Area::Evidence }
                }
                li {
                    span { "{t.get(Area::Understanding.label())}" }
                    AreaOpenLink { topic_id: topic.clone(), area: Area::Understanding }
                }
                li {
                    span { "{t.get(Area::Decision.label())}" }
                    AreaOpenLink { topic_id: topic, area: Area::Decision }
                }
            }
        }
    }
}

/// A link into one of the topic's work areas. It moves through the router (a
/// modified click keeps the browser's behavior) and focus goes to the screen
/// after the move, as for the navigation's links.
#[component]
fn AreaOpenLink(topic_id: String, area: Area) -> Element {
    let t = use_text();
    let to = match area {
        Area::Evidence => Route::Evidence { topic_id },
        Area::Understanding => Route::Understanding { topic_id },
        _ => Route::Decision { topic_id },
    };
    let href = to.to_string();
    rsx! {
        a {
            class: "link-control",
            href: "{href}",
            onclick: move |event: MouseEvent| {
                if event.modifiers().is_empty() {
                    event.prevent_default();
                    navigator().push(to.clone());
                    crate::section_scroll::focus_main_when_settled();
                }
            },
            "{t.get(Msg::AreaOpen(t.get(area.label()).into_owned()))}"
        }
    }
}
