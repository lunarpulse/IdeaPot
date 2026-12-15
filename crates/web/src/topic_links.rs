//! Where a link to a record of a topic goes. A topic is split into areas (the
//! overview, evidence and claims, understanding and stance, decision,
//! concepts, impact, artifacts, client relay and settings), and every in-app
//! link to a claim, material,
//! invariant, objection, relation, understanding, decision, concept, meaning,
//! change, participation objection, execution, generated draft or export
//! record names its area here, so no surface builds a `#fragment` for a
//! record that lives on another screen.
//!
//! Inside the understanding and decision screens a claim or objection link
//! stays on the same page: those screens show the same records in place, in
//! the opened evidence disclosure.

use std::borrow::Cow;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;

use crate::context_header::{ContentView, TopicContext};
use crate::form::record_anchor;
use crate::workspace_nav::Area;

/// The area that shows the record an anchor names, seen from `current`.
pub(crate) fn anchor_area(anchor: &str, current: Area) -> Area {
    if anchor.starts_with("claim-") || anchor.starts_with("objection-") {
        return match current {
            Area::Understanding | Area::Decision => current,
            _ => Area::Evidence,
        };
    }
    if anchor.starts_with("material-")
        || anchor.starts_with("invariant-")
        || anchor.starts_with("relation-")
    {
        return Area::Evidence;
    }
    if anchor == "understanding" {
        return Area::Understanding;
    }
    if anchor == "decision" || anchor.starts_with("decision-") {
        return Area::Decision;
    }
    // The concepts screen's records by their public numbers (its relation
    // and link rows are reached only from that screen itself).
    if anchor.starts_with("concept-") || anchor.starts_with("meaning-") {
        return Area::Concepts;
    }
    // The impact screen's change rows, participation scope and objections,
    // and the executions it shows (the server's attention items name an
    // execution by `execution-{n}`).
    if anchor.starts_with("impact-") || anchor.starts_with("execution-") {
        return Area::Impact;
    }
    // The artifacts area's two screens: a generated draft (by its kind and
    // number) on the artifacts screen, an export record (by its number) on
    // the handoff screen (see [`screen_path`]).
    if anchor.starts_with("artifact-draft-") || anchor.starts_with(HANDOFF_RECORD) {
        return Area::Artifacts;
    }
    // The client relay screen's records by their numbers (questions,
    // statements, relays, no responses, result relays and responses).
    if anchor.starts_with("client-statement-")
        || anchor.starts_with("client-review-")
        || anchor.starts_with("client-question-")
        || anchor.starts_with("client-result-relay-")
    {
        return Area::ClientRelay;
    }
    // The settings screen's two panels (the attention list's link names the
    // notification panel's heading).
    if anchor.starts_with("notification-settings") || anchor.starts_with("settings-") {
        return Area::SharingSettings;
    }
    Area::Overview
}

/// What the page calls the anchor of an export record: the handoff screen's,
/// in the artifacts area.
const HANDOFF_RECORD: &str = "handoff-record-";

/// The path of an area of `topic_id` (the overview for an area outside the
/// topic's screens).
pub(crate) fn area_path(topic_id: &str, area: Area) -> String {
    match area {
        Area::Evidence => format!("/topics/{topic_id}/evidence"),
        Area::Understanding => format!("/topics/{topic_id}/understanding"),
        Area::Decision => format!("/topics/{topic_id}/decision"),
        Area::Concepts => format!("/topics/{topic_id}/concepts"),
        Area::Impact => format!("/topics/{topic_id}/impact"),
        Area::Artifacts => format!("/topics/{topic_id}/artifacts"),
        Area::ClientRelay => crate::client_relay::client_relay_href(topic_id),
        Area::SharingSettings => format!("/topics/{topic_id}/sharing-settings"),
        _ => format!("/topic/{topic_id}"),
    }
}

/// Whether `anchor` of `area` is shown on the artifacts area's handoff
/// screen (an export record) rather than on the area's own screen.
pub(crate) fn on_handoff_screen(anchor: &str, area: Area) -> bool {
    area == Area::Artifacts && anchor.starts_with(HANDOFF_RECORD)
}

/// The path of the screen of `area` that shows `anchor`: the area's own path,
/// except an export record, which the artifacts area shows on its handoff
/// screen.
pub(crate) fn screen_path(topic_id: &str, anchor: &str, area: Area) -> String {
    if on_handoff_screen(anchor, area) {
        return crate::artifacts::handoff::handoff_href(topic_id);
    }
    area_path(topic_id, area)
}

/// The address for `anchor` of `topic_id` including its path, whatever screen
/// the link is on (for a link outside the topic's screens, such as the home
/// list). A link that names an area itself (`understanding`, `decision`)
/// carries no fragment.
pub(crate) fn anchor_path(topic_id: &str, anchor: &str, current: Area) -> String {
    let path = screen_path(topic_id, anchor, anchor_area(anchor, current));
    if anchor == "understanding" || anchor == "decision" {
        return path;
    }
    format!("{path}#{anchor}")
}

/// The `href` for `anchor` of `topic_id`, seen from `current`. The area's own
/// screen gets the bare fragment (no router move); an export record, on the
/// artifacts area's second screen, always carries its path.
pub(crate) fn anchor_href(topic_id: &str, anchor: &str, current: Area) -> String {
    if anchor_area(anchor, current) == current
        && anchor != "understanding"
        && anchor != "decision"
        && !anchor.starts_with(HANDOFF_RECORD)
    {
        return format!("#{anchor}");
    }
    anchor_path(topic_id, anchor, current)
}

/// The address of a record of `topic_id` for a link on a surface outside the
/// record's own screen (impact review, client relay, concepts, artifacts,
/// the lists).
pub(crate) fn record_href(
    topic_id: impl std::fmt::Display,
    anchor: impl std::fmt::Display,
) -> String {
    anchor_path(&topic_id.to_string(), &anchor.to_string(), Area::Overview)
}

/// The topic and screen a link is rendered on, provided by the topic frame to
/// the parts that build record links without knowing where they are shown (the
/// private AI answers and the partial-perspective notice).
#[derive(Clone)]
pub(crate) struct AnchorScope {
    pub(crate) topic_id: String,
    pub(crate) area: Memo<Area>,
}

impl AnchorScope {
    pub(crate) fn href(&self, anchor: &str) -> String {
        anchor_href(&self.topic_id, anchor, (self.area)())
    }
}

/// Whether following `href` (as `anchor_href` built it) stays on the current
/// page, so the caller scrolls instead of asking the router to move.
pub(crate) fn stays_on_page(href: &str) -> bool {
    href.starts_with('#')
}

/// The area and fragment a `/topic…` address names, for a route move that has
/// to scroll once the destination has drawn (`None` for a plain path).
pub(crate) fn fragment_of(href: &str) -> Option<&str> {
    href.split_once('#').map(|(_, fragment)| fragment)
}

/// Whether a click on `target` moves through the router: an unmodified click
/// on an address that leaves the page. A bare fragment and a modified click
/// (new tab, new window, download) keep the browser's own behavior.
pub(crate) fn moves_through_router(unmodified: bool, target: &str) -> bool {
    unmodified && !stays_on_page(target)
}

/// A click on an in-app link: it moves through the router (no document
/// reload, so the frame's state survives), focus goes to the new screen and
/// the record's fragment scrolls into view once it has drawn.
pub(crate) fn follow_in_app(event: &MouseEvent, target: &str) {
    if !moves_through_router(event.modifiers().is_empty(), target) {
        return;
    }
    event.prevent_default();
    go_in_app(target);
}

/// Moves to an in-app address through the router (no document reload, so
/// the frame's state survives): focus goes to the new screen and the
/// fragment scrolls into view once it has drawn. A control that leads
/// somewhere without carrying the address in its markup uses it directly.
pub(crate) fn go_in_app(target: &str) {
    navigator().push(target.to_owned());
    crate::section_scroll::focus_main_when_settled();
    if let Some(fragment) = fragment_of(target) {
        crate::section_scroll::scroll_into_view_when_drawn(fragment);
    }
}

/// Whether a click on `target` is a jump to a record on the same screen that
/// also takes the focus there: an unmodified click on a bare fragment.
pub(crate) fn focuses_on_page(unmodified: bool, target: &str) -> bool {
    unmodified && stays_on_page(target)
}

/// A click on a link to a record on the same screen: the browser's own jump
/// scrolls to it and the record (`tabindex=-1`) takes the focus once the
/// renderer has settled; a modified click keeps the browser's behavior.
pub(crate) fn focus_on_page(event: &MouseEvent, target: &str) {
    if !focuses_on_page(event.modifiers().is_empty(), target) {
        return;
    }
    if let Some(fragment) = fragment_of(target) {
        crate::section_scroll::focus_element_when_settled(fragment);
    }
}

/// What the page calls the anchor of a request the member sent, in the
/// private panel: a link to it opens the panel first.
const SENT_RECORD: &str = "sent-request-";

/// Whether following `target` goes to a record the private panel holds (the
/// panel is closed until it is opened, so a link to it must open it).
pub(crate) fn opens_panel(target: &str) -> bool {
    fragment_of(target).is_some_and(|fragment| fragment.starts_with(SENT_RECORD))
}

/// A click on a link: a link to a record the private panel holds opens the
/// panel and takes the focus to that record once it is shown; every other
/// link is [`follow_in_app`].
fn follow_link(event: &MouseEvent, target: &str, context: Option<TopicContext>) {
    if !event.modifiers().is_empty() || !opens_panel(target) {
        follow_in_app(event, target);
        return;
    }
    let (Some(context), Some(fragment)) = (context, fragment_of(target)) else {
        follow_in_app(event, target);
        return;
    };
    let mut open = context.assistant;
    open.set(true);
    if stays_on_page(target) {
        // The browser's own jump would land on a hidden record.
        event.prevent_default();
    } else {
        follow_in_app(event, target);
    }
    crate::section_scroll::focus_element_when_settled(fragment);
}

/// The record anchor a link to a record carries: the server names an expert
/// request, a claim or a material by its identifier in the anchor it puts on
/// an attention item, and the page names the record by a pseudonym
/// ([`record_anchor`]) that never carries the identifier. Any other anchor,
/// and a tail that is not an identifier, is the anchor as it is.
pub(crate) fn record_link_anchor(anchor: &str) -> Cow<'_, str> {
    for (prefix, kind) in [
        ("sent-expert-question-", "sent-request"),
        ("incoming-expert-question-", "incoming-request"),
        ("claim-", "claim"),
        ("material-", "material"),
    ] {
        if let Some(tail) = anchor.strip_prefix(prefix) {
            if let Ok(id) = Uuid::parse_str(tail) {
                return Cow::Owned(record_anchor(kind, &id));
            }
        }
    }
    Cow::Borrowed(anchor)
}

/// A click on a link to what only the exploration view shows: a move through
/// the router turns that view on before it goes, as the frame does for a
/// record a link names that the current screen does not show, so the
/// destination does not hide it behind the official content. A modified
/// click (a new tab or window) moves nothing here.
fn reveal_exploration(event: &MouseEvent, target: &str, context: Option<TopicContext>) {
    if !moves_through_router(event.modifiers().is_empty(), target) {
        return;
    }
    if let Some(context) = context {
        let mut view = context.view;
        if *view.peek() != ContentView::Exploration {
            view.set(ContentView::Exploration);
        }
    }
}

/// A link to an in-app address that moves through the router; `exploration`
/// says the address shows what it leads to only in the exploration view.
#[component]
pub(crate) fn InAppLink(
    href: String,
    #[props(default)] class: Option<String>,
    #[props(default)] id: Option<String>,
    #[props(default)] exploration: bool,
    children: Element,
) -> Element {
    let target = href.clone();
    let context = try_use_context::<TopicContext>();
    rsx! {
        a {
            id,
            class,
            href: "{href}",
            onclick: move |event: MouseEvent| {
                if exploration {
                    reveal_exploration(&event, &target, context);
                }
                follow_link(&event, &target, context)
            },
            {children}
        }
    }
}

/// The address a link for `anchor` carries, with its router move: inside the
/// frame a click on a link to another area moves through the router (no
/// document reload) and scrolls to the record once the destination has drawn
/// it; a link to a record on the same page is the browser's own jump.
#[component]
pub(crate) fn TopicLink(
    topic_id: String,
    anchor: String,
    current: Area,
    #[props(default)] class: Option<String>,
    #[props(default)] id: Option<String>,
    children: Element,
) -> Element {
    let href = anchor_href(&topic_id, &anchor, current);
    let target = href.clone();
    let context = try_use_context::<TopicContext>();
    rsx! {
        a {
            id,
            class: class.unwrap_or_else(|| "link-control".to_owned()),
            href: "{href}",
            onclick: move |event: MouseEvent| follow_link(&event, &target, context),
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T: &str = "t1";

    #[test]
    fn topic_links_route_each_anchor_to_its_area() {
        // (anchor, from Overview/Evidence, from Understanding, from Decision)
        let cases: [(&str, Area); 17] = [
            ("claim-c1", Area::Evidence),
            ("objection-o1", Area::Evidence),
            ("material-m1", Area::Evidence),
            ("invariant-i1", Area::Evidence),
            ("relation-disputes-a-b", Area::Evidence),
            ("understanding", Area::Understanding),
            ("decision", Area::Decision),
            ("decision-wording", Area::Decision),
            ("concept-2", Area::Concepts),
            ("meaning-3", Area::Concepts),
            ("related-member-x", Area::Overview),
            ("execution-e1", Area::Impact),
            ("impact-change-v3", Area::Impact),
            ("impact-scope-objection-1", Area::Impact),
            ("incoming-request-0123456789ab", Area::Overview),
            ("sent-request-0123456789ab", Area::Overview),
            ("official-content-heading", Area::Overview),
        ];
        for (anchor, area) in cases {
            for current in [Area::Overview, Area::Evidence, Area::Impact] {
                assert_eq!(
                    anchor_area(anchor, current),
                    area,
                    "{anchor} from {current:?}"
                );
            }
        }
        // Positive control for the in-place exception: the same claim anchor is
        // another area's record only from understanding and decision.
        assert_eq!(
            anchor_area("claim-c1", Area::Understanding),
            Area::Understanding
        );
        assert_eq!(anchor_area("claim-c1", Area::Decision), Area::Decision);
        assert_eq!(
            anchor_area("objection-o1", Area::Understanding),
            Area::Understanding
        );
        // Material, invariant and relation records are on the evidence screen
        // even from there.
        assert_eq!(anchor_area("material-m1", Area::Decision), Area::Evidence);
    }

    #[test]
    fn concept_and_meaning_anchors_lead_to_the_concepts_screen() {
        assert_eq!(
            anchor_href(T, "meaning-2", Area::Evidence),
            "/topics/t1/concepts#meaning-2"
        );
        assert_eq!(
            anchor_href(T, "concept-1", Area::Overview),
            "/topics/t1/concepts#concept-1"
        );
        // On the concepts screen itself the browser jumps in place.
        assert_eq!(anchor_href(T, "meaning-2", Area::Concepts), "#meaning-2");
        assert_eq!(area_path(T, Area::Concepts), "/topics/t1/concepts");
        // The concepts screen's relation rows are its own fragments; a
        // `relation-` anchor stays the evidence screen's (S-02) record.
        assert_eq!(
            anchor_area("relation-depends-on-a-b", Area::Concepts),
            Area::Evidence
        );
    }

    #[test]
    fn impact_and_execution_anchors_name_the_impact_area() {
        // The server's attention link to an execution and the impact
        // screen's own records lead to the impact screen.
        assert_eq!(
            anchor_href(T, "execution-1", Area::Overview),
            "/topics/t1/impact#execution-1"
        );
        assert_eq!(
            record_href(T, "execution-1"),
            "/topics/t1/impact#execution-1"
        );
        assert_eq!(
            anchor_href(T, "impact-scope-objection-2", Area::Decision),
            "/topics/t1/impact#impact-scope-objection-2"
        );
        // On the impact screen itself the browser jumps in place.
        assert_eq!(anchor_href(T, "execution-1", Area::Impact), "#execution-1");
        assert_eq!(area_path(T, Area::Impact), "/topics/t1/impact");
        // Positive control: a decision anchor that names the impact stays the
        // decision screen's.
        assert_eq!(
            anchor_area("decision-impact-link", Area::Overview),
            Area::Decision
        );
    }

    #[test]
    fn client_relay_anchors_resolve_to_the_client_relay_area() {
        // Questions, statements, result relays and responses (and the rows
        // under them) are the client relay screen's, from everywhere.
        for anchor in [
            "client-question-1",
            "client-question-relay-2",
            "client-question-no-response-1",
            "client-statement-3",
            "client-result-relay-1",
            "client-review-2",
        ] {
            for current in [Area::Overview, Area::Evidence, Area::Impact] {
                assert_eq!(anchor_area(anchor, current), Area::ClientRelay, "{anchor}");
            }
        }
        assert_eq!(
            anchor_href(T, "client-statement-3", Area::Impact),
            "/topics/t1/client-relay#client-statement-3"
        );
        // On the client relay screen itself the browser jumps in place.
        assert_eq!(
            anchor_href(T, "client-question-1", Area::ClientRelay),
            "#client-question-1"
        );
        // Positive control: an anchor of no screen stays the overview's.
        assert_eq!(
            anchor_area("client-relay-summary", Area::Impact),
            Area::Overview
        );
    }

    #[test]
    fn settings_anchors_resolve_to_the_settings_area() {
        // The attention list's link and the two panels' landings name the
        // settings screen, from everywhere.
        for anchor in [
            "notification-settings-heading",
            "notification-settings",
            "settings-sharing",
        ] {
            for current in [Area::Overview, Area::Impact, Area::ClientRelay] {
                assert_eq!(anchor_area(anchor, current), Area::SharingSettings);
            }
        }
        assert_eq!(
            anchor_href(T, "notification-settings-heading", Area::Overview),
            "/topics/t1/sharing-settings#notification-settings-heading"
        );
        // On the settings screen itself the browser jumps in place.
        assert_eq!(
            anchor_href(T, "settings-sharing", Area::SharingSettings),
            "#settings-sharing"
        );
        // Positive control: an anchor of no screen stays the overview's.
        assert_eq!(anchor_area("topic-summary", Area::Impact), Area::Overview);
    }

    #[test]
    fn draft_and_export_anchors_name_the_artifacts_area_and_its_two_screens() {
        // A generated draft (by its kind and number) is the artifacts
        // screen's record, from everywhere.
        for anchor in ["artifact-draft-2", "artifact-draft-ux-1"] {
            for current in [Area::Overview, Area::Impact, Area::Concepts] {
                assert_eq!(anchor_area(anchor, current), Area::Artifacts);
            }
        }
        assert_eq!(
            record_href(T, "artifact-draft-ux-1"),
            "/topics/t1/artifacts#artifact-draft-ux-1"
        );
        assert_eq!(
            anchor_href(T, "artifact-draft-2", Area::Impact),
            "/topics/t1/artifacts#artifact-draft-2"
        );
        // On the artifacts screen itself the browser jumps in place.
        assert_eq!(
            anchor_href(T, "artifact-draft-2", Area::Artifacts),
            "#artifact-draft-2"
        );
        assert_eq!(area_path(T, Area::Artifacts), "/topics/t1/artifacts");
        // An export record is the same area's, shown on its handoff screen:
        // its address carries that path, even from the artifacts screen.
        assert_eq!(
            anchor_area("handoff-record-1", Area::Overview),
            Area::Artifacts
        );
        assert_eq!(
            screen_path(T, "handoff-record-1", Area::Artifacts),
            "/topics/t1/handoff"
        );
        assert_eq!(
            record_href(T, "handoff-record-1"),
            "/topics/t1/handoff#handoff-record-1"
        );
        assert_eq!(
            anchor_href(T, "handoff-record-3", Area::Artifacts),
            "/topics/t1/handoff#handoff-record-3"
        );
        // Positive control: another anchor of the area keeps the area's path.
        assert_eq!(
            screen_path(T, "artifact-draft-2", Area::Artifacts),
            "/topics/t1/artifacts"
        );
        // The frame's move to a record on another screen takes the same
        // decision: an export record is the handoff screen's, a draft or
        // another area's anchor is not.
        assert!(on_handoff_screen("handoff-record-1", Area::Artifacts));
        assert!(!on_handoff_screen("artifact-draft-2", Area::Artifacts));
        assert!(!on_handoff_screen("handoff-record-1", Area::Overview));
    }

    #[test]
    fn hrefs_name_the_path_and_keep_the_fragment() {
        assert_eq!(
            anchor_href(T, "claim-c1", Area::Overview),
            "/topics/t1/evidence#claim-c1"
        );
        assert_eq!(anchor_href(T, "claim-c1", Area::Evidence), "#claim-c1");
        assert_eq!(anchor_href(T, "claim-c1", Area::Decision), "#claim-c1");
        assert_eq!(
            anchor_href(T, "material-m1", Area::Decision),
            "/topics/t1/evidence#material-m1"
        );
        assert_eq!(
            anchor_href(T, "understanding", Area::Overview),
            "/topics/t1/understanding"
        );
        assert_eq!(
            anchor_href(T, "understanding", Area::Understanding),
            "/topics/t1/understanding"
        );
        assert_eq!(
            anchor_href(T, "decision", Area::Evidence),
            "/topics/t1/decision"
        );
        assert_eq!(
            anchor_href(T, "decision-wording", Area::Overview),
            "/topics/t1/decision#decision-wording"
        );
        assert_eq!(
            anchor_href(T, "execution-e1", Area::Evidence),
            "/topics/t1/impact#execution-e1"
        );
        assert_eq!(
            anchor_href(T, "related-member-x", Area::Overview),
            "#related-member-x"
        );
    }

    #[test]
    fn only_an_unmodified_click_on_another_page_moves_through_the_router() {
        let away = "/topics/t1/evidence#claim-c1";
        assert!(moves_through_router(true, away));
        // A modified click keeps the browser's behavior (new tab, new window).
        assert!(!moves_through_router(false, away));
        // A bare fragment is the browser's own jump.
        assert!(!moves_through_router(true, "#claim-c1"));
    }

    #[test]
    fn a_jump_to_a_record_on_the_same_screen_takes_the_focus() {
        // The summary's "Waiting for the client" lines: the record takes the
        // focus after the browser's own jump.
        assert!(focuses_on_page(true, "#client-question-1"));
        // A modified click and a move to another screen do not.
        assert!(!focuses_on_page(false, "#client-question-1"));
        assert!(!focuses_on_page(
            true,
            "/topics/t1/client-relay#client-question-1"
        ));
    }

    #[test]
    fn only_a_bare_fragment_stays_on_the_page() {
        assert!(stays_on_page("#claim-c1"));
        assert!(!stays_on_page("/topics/t1/evidence#claim-c1"));
        assert_eq!(
            fragment_of("/topics/t1/evidence#claim-c1"),
            Some("claim-c1")
        );
        assert_eq!(fragment_of("/topics/t1/decision"), None);
    }

    #[test]
    fn an_anchor_into_the_panel_opens_it() {
        // A bare fragment on the same page and an address on another screen.
        assert!(opens_panel("#sent-request-0123456789ab"));
        assert!(opens_panel("/topic/t1#sent-request-0123456789ab"));
        // Positive control: the page's other records open nothing.
        assert!(!opens_panel("#claim-c1"));
        assert!(!opens_panel("#incoming-request-0123456789ab"));
        assert!(!opens_panel("/topics/t1/decision"));
        assert!(!opens_panel("/topic/t1"));
    }

    #[test]
    fn record_link_anchor_rewrites_the_expert_and_claim_anchors() {
        let id = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
        assert_eq!(
            record_link_anchor(&format!("sent-expert-question-{id}")),
            record_anchor("sent-request", &id)
        );
        assert_eq!(
            record_link_anchor(&format!("incoming-expert-question-{id}")),
            record_anchor("incoming-request", &id)
        );
        assert_eq!(
            record_link_anchor(&format!("claim-{id}")),
            record_anchor("claim", &id)
        );
        assert_eq!(
            record_link_anchor(&format!("material-{id}")),
            record_anchor("material", &id)
        );
        // The rewritten anchor carries no identifier.
        for anchor in [
            format!("sent-expert-question-{id}"),
            format!("incoming-expert-question-{id}"),
            format!("claim-{id}"),
            format!("material-{id}"),
        ] {
            assert!(
                !record_link_anchor(&anchor).contains(&id.to_string()),
                "{anchor}"
            );
        }
        // Every other anchor, and a tail that is not an identifier, is as it is.
        for anchor in [
            "claim-c1",
            "claim-",
            "claim-history-0123456789ab",
            "claim-0123456789ab",
            "material-c1",
            "material-",
            "material-0123456789ab",
            "material-not-an-identifier-at-all-0000000000",
            "understanding",
            "sent-expert-question-r1",
            "incoming-expert-question-r1",
            "incoming-expert-question-",
            "sent-request-0123456789ab",
        ] {
            assert_eq!(record_link_anchor(anchor), anchor, "{anchor}");
        }
    }

    #[test]
    fn a_material_attention_link_lands_on_the_material_record_in_the_evidence_area() {
        let id = Uuid::from_u128(0x0123_4567_89ab_cdef_0123_4567_89ab_cdef);
        let given = format!("material-{id}");
        let anchor = record_link_anchor(&given);
        assert_eq!(anchor, record_anchor("material", &id));
        assert_eq!(anchor, "material-456789abcdef");
        // The home list and a topic's own list build the address from the
        // translated anchor: the evidence area from anywhere, and the
        // fragment is the element id S-05 draws.
        for current in [Area::Overview, Area::Impact, Area::Decision] {
            assert_eq!(anchor_area(&anchor, current), Area::Evidence);
            assert_eq!(
                anchor_href(T, &anchor, current),
                "/topics/t1/evidence#material-456789abcdef"
            );
        }
        assert_eq!(
            record_href(T, &anchor),
            "/topics/t1/evidence#material-456789abcdef"
        );
        assert_eq!(
            anchor_href(T, &anchor, Area::Evidence),
            "#material-456789abcdef"
        );
        // A foreign identifier keeps the evidence area and stays as it is.
        assert_eq!(
            anchor_area("material-foreign", Area::Overview),
            Area::Evidence
        );
    }
}
