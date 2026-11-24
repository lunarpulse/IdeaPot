//! The topic overview (`/topic/:id`): first the one ordered list of what needs
//! the person's attention (its first item the next step, the same items in
//! the same order as the home's for this topic), then the current context and
//! the state of each area (the client relay's from the frame's summary read).
//! Its one place for forms is the requests an expert is asked, which the
//! recipient answers where they are listed. The executions are the impact
//! area's.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_wire::agreement::{DecisionUnderstandingWire, TopicAgreementWire};
use ideapot_wire::understanding::TopicUnderstandingWire;
use ideapot_wire::workbench::TopicWorkbenchWire;

use crate::attention::{AttentionMarks, AttentionPart, AttentionSection, AttentionView};
use crate::context_header::{ContentView, TopicContext};
use crate::context_summary::ContextSummary;
use crate::i18n::{use_text, Msg, Text};
use crate::member_states::{
    is_consensus, member_rows, own_stance, own_understanding, StanceState, StatementState,
};
use crate::routes::Route;
use crate::topic_frame::{use_hydrated, AreaPending, TopicFrameState};
use crate::workspace_nav::Area;

/// The overview screen of the frame's topic.
#[component]
pub(crate) fn Overview(id: String) -> Element {
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    // The attention list's read starts the first time the overview opens and
    // then lives with the frame: the screen only shows it.
    let mut attention_active = state.attention.active;
    use_effect(move || {
        if !*attention_active.peek() {
            attention_active.set(true);
        }
    });
    // So does the client relay summary read (the area status's line).
    let mut relay_summary_active = state.relay_summary_active;
    use_effect(move || {
        if !*relay_summary_active.peek() {
            relay_summary_active.set(true);
        }
    });
    let read_again = context.read_again;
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
            attention: state.attention.view(),
            marks: state.attention.marks,
            onretry: move |()| {
                let mut read_again = read_again;
                read_again += 1;
            },
            detail_request: state.detail_request,
            understanding: state.understanding.snapshot().map(|read| read.data.clone()),
            agreement: state.agreement.snapshot().map(|read| read.data.clone()),
            relay_summary: state.client_relay_summary.snapshot().map(|read| read.data.clone()),
            relay_failed: state.client_relay_summary.failed(),
        }
    }
}

/// What the overview shows for one workbench read and the frame's attention
/// read.
#[component]
pub(crate) fn OverviewView(
    topic_id: String,
    data: Rc<TopicWorkbenchWire>,
    cursor: String,
    official: bool,
    hydrated: bool,
    attention: AttentionView,
    marks: AttentionMarks,
    /// The header's Read again: what the list's own Read again does.
    onretry: EventHandler<()>,
    detail_request: Signal<Option<crate::topic_frame::DetailRequest>>,
    /// The frame's understanding and agreement reads, once they are applied:
    /// the state lines of the two areas say the viewer's own states.
    #[props(default)]
    understanding: Option<Rc<TopicUnderstandingWire>>,
    #[props(default)] agreement: Option<Rc<TopicAgreementWire>>,
    /// The frame's client relay summary read, once applied, and whether its
    /// latest read failed.
    #[props(default)]
    relay_summary: Option<Rc<ideapot_wire::client_relay::ClientRelaySummaryWire>>,
    #[props(default)] relay_failed: bool,
) -> Element {
    let id = topic_id;
    let official_text = crate::i18n::use_text();
    rsx! {
        section {
            class: "section stack",
            "data-area": "overview",
            "data-hydrated": "{hydrated}",
            "data-reflected-cursor": "{cursor}",
            AttentionSection {
                part: AttentionPart::List,
                view: attention,
                marks,
                onretry,
                lead: true,
            }
            if official {
                crate::official::OfficialContent {
                    key: "official-{id}",
                    topic_id: id.clone(),
                    points: crate::official::open_points(&data, official_text),
                    detail_request,
                }
            }
            div { hidden: official,
                ContextSummary { data: data.clone(), current: Area::Overview, related_members: true }
            }
            AreaStatus { data, understanding, agreement, relay_summary, relay_failed }
            crate::expert_records::IncomingExpertRequests { key: "incoming-expert-requests-{id}", topic_id: id.clone() }
        }
    }
}

/// What the viewer's own states say, for the overview's two state lines: the
/// understanding and stance line from the understanding read, the statement
/// and consensus line from the agreement read. Nothing of any other member
/// (not a handle, not a state): only the viewer's own and the counts. A line
/// whose read is not there yet is `None`.
fn own_state_lines(
    understanding: Option<&TopicUnderstandingWire>,
    agreement: Option<&TopicAgreementWire>,
    t: Text,
) -> (Option<String>, Option<String>) {
    let understanding_line = understanding.map(|data| {
        let current = data.topic_version;
        let checked = own_understanding(
            data.my_checks.first(),
            &DecisionUnderstandingWire::NoneYet,
            current,
        );
        let stance = match own_stance(Some(data), current) {
            StanceState::None => t.get(Msg::AreaStatusNoStance).into_owned(),
            recorded => recorded.name(t),
        };
        t.get(Msg::AreaStatusUnderstanding {
            understanding: checked.name(t),
            stance,
        })
        .into_owned()
    });
    let decision_line = agreement.map(|data| {
        let statement = member_rows(data, understanding)
            .into_iter()
            .find(|row| row.is_viewer)
            .map(|row| row.statement);
        match statement {
            Some(StatementState::NoDecision) | None => t.get(Msg::StatementNoDecision).into_owned(),
            Some(StatementState::NotRelated) => t.get(Msg::AreaStatusNotRelated).into_owned(),
            Some(statement) => t
                .get(Msg::AreaStatusDecision {
                    statement: statement.name(t),
                    consensus: t
                        .get(if is_consensus(data) {
                            Msg::StatusConsensus
                        } else {
                            Msg::StatusNotConsensus
                        })
                        .into_owned(),
                    agree: data.consensus.agree,
                    related: data.consensus.related,
                })
                .into_owned(),
        }
    });
    (understanding_line, decision_line)
}

/// The state of each area, and the way into it.
#[component]
fn AreaStatus(
    data: Rc<TopicWorkbenchWire>,
    understanding: Option<Rc<TopicUnderstandingWire>>,
    agreement: Option<Rc<TopicAgreementWire>>,
    #[props(default)] relay_summary: Option<Rc<ideapot_wire::client_relay::ClientRelaySummaryWire>>,
    #[props(default)] relay_failed: bool,
) -> Element {
    let t = use_text();
    let topic = data.topic_id.to_string();
    let (understanding_line, decision_line) =
        own_state_lines(understanding.as_deref(), agreement.as_deref(), t);
    let understanding_text =
        understanding_line.unwrap_or_else(|| t.get(Area::Understanding.label()).into_owned());
    let decision_text = decision_line.unwrap_or_else(|| t.get(Area::Decision.label()).into_owned());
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
                    span { "{understanding_text}" }
                    AreaOpenLink { topic_id: topic.clone(), area: Area::Understanding }
                }
                li {
                    span { "{decision_text}" }
                    AreaOpenLink { topic_id: topic.clone(), area: Area::Decision }
                }
                crate::client_relay_area::AreaStatusRelayLine { summary: relay_summary, failed: relay_failed,
                    AreaOpenLink { topic_id: topic, area: Area::ClientRelay, id: "client-relay-link" }
                }
            }
        }
    }
}

/// A link into one of the topic's work areas. It moves through the router (a
/// modified click keeps the browser's behavior) and focus goes to the screen
/// after the move, as for the navigation's links.
#[component]
fn AreaOpenLink(
    topic_id: String,
    area: Area,
    #[props(default)] id: Option<&'static str>,
) -> Element {
    let t = use_text();
    let to = match area {
        Area::Evidence => Route::Evidence { topic_id },
        Area::Understanding => Route::Understanding { topic_id },
        Area::ClientRelay => Route::ClientRelay { topic_id },
        _ => Route::Decision { topic_id },
    };
    let href = to.to_string();
    rsx! {
        a {
            id,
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

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::form::tests::fixtures;
    use crate::member_states::tests::{agreement, check, decision, member, stance, understanding};
    use crate::member_states::{member_rows, MemberStateTable};
    use ideapot_wire::agreement::DecisionStatementWire;
    use ideapot_wire::UiLocale;

    #[derive(Clone, PartialEq)]
    struct StatusProps {
        understanding: Option<TopicUnderstandingWire>,
        agreement: Option<TopicAgreementWire>,
        locale: UiLocale,
    }

    #[component]
    fn StatusHarness(props: StatusProps) -> Element {
        use_context_provider(|| props.locale);
        let data = fixtures::topic_data(vec![]);
        rsx! {
            AreaStatus {
                data: Rc::new(data),
                understanding: props.understanding.map(Rc::new),
                agreement: props.agreement.map(Rc::new),
            }
        }
    }

    fn render_status(
        understanding: Option<TopicUnderstandingWire>,
        agreement: Option<TopicAgreementWire>,
        locale: UiLocale,
    ) -> String {
        let mut vdom = VirtualDom::new_with_props(
            StatusHarness,
            StatusProps {
                understanding,
                agreement,
                locale,
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    /// The viewer is the owner; the other member's handle is `observer`.
    fn reads() -> (TopicUnderstandingWire, TopicAgreementWire) {
        let mut mine = understanding();
        mine.topic_version = 7;
        mine.my_checks = vec![check("Aligned", 7)];
        // The viewer's private stance and a stance the observer shared.
        mine.my_stances = vec![stance("owner", "Undecided", "Holder", 3, 7)];
        mine.shared_stances = vec![stance("observer", "Oppose", "TopicMembers", 4, 7)];
        let mut members = vec![member("owner", true), member("observer", false)];
        members[0].statement = Some(DecisionStatementWire {
            position: "Agree".into(),
            wording_version: 1,
            topic_version: 7,
            reason: Some("Because".into()),
            recorded_at_micros: 0,
        });
        let mut together = agreement(members);
        together.topic_version = 7;
        together.decision = Some(decision());
        together.consensus.agree = 1;
        together.consensus.not_stated = 1;
        (mine, together)
    }

    #[test]
    fn area_status_says_only_my_state_and_counts() {
        let (mine, together) = reads();
        let html = render_status(Some(mine.clone()), Some(together.clone()), UiLocale::En);
        for line in [
            "Your understanding: Aligned at Topic v7 · Your stance: Undecided",
            "Your statement: Agree (v1) · Not consensus — 1 of 2 related members agree",
        ] {
            assert!(html.contains(line), "{line}: {html}");
        }
        // Nothing of the other member: not the handle, not their stance, not
        // the reason of anyone's statement.
        for other in ["observer", "Oppose", "Because"] {
            assert!(!html.contains(other), "{other}: {html}");
        }
        // Positive control: the member table of the same reads does name them.
        let table = {
            #[component]
            fn Table(rows: Vec<crate::member_states::MemberRow>) -> Element {
                rsx! { MemberStateTable { rows, decision_area: true } }
            }
            let mut vdom = VirtualDom::new_with_props(
                Table,
                TableProps {
                    rows: member_rows(&together, Some(&mine)),
                },
            );
            vdom.rebuild_in_place();
            dioxus_ssr::render(&vdom)
        };
        assert!(table.contains("observer"), "{table}");
        assert!(table.contains("Oppose"), "{table}");
    }

    #[test]
    fn area_status_before_the_reads_says_only_the_area_names() {
        let html = render_status(None, None, UiLocale::En);
        assert!(html.contains("Understanding and stance"), "{html}");
        assert!(!html.contains("Your understanding"), "{html}");
        assert!(!html.contains("Your statement"), "{html}");
        // One read at a time: each line follows its own read.
        let (mine, together) = reads();
        let only_understanding = render_status(Some(mine), None, UiLocale::En);
        assert!(only_understanding.contains("Your understanding"));
        assert!(!only_understanding.contains("Your statement"));
        let only_agreement = render_status(None, Some(together), UiLocale::En);
        assert!(only_agreement.contains("Your statement"));
        assert!(!only_agreement.contains("Your understanding"));
    }

    #[test]
    fn area_status_names_no_decision_a_viewer_outside_it_and_no_check() {
        let (mut mine, mut together) = reads();
        // A decision that does not exist yet.
        together.decision = None;
        let html = render_status(Some(mine.clone()), Some(together.clone()), UiLocale::En);
        assert!(html.contains("No decision wording yet"), "{html}");
        assert!(!html.contains("Not consensus"), "{html}");
        // A viewer who is not related to the decision.
        together.decision = Some(decision());
        together.viewer_related = false;
        together.related_members[0].is_viewer = false;
        let html = render_status(Some(mine.clone()), Some(together), UiLocale::En);
        assert!(
            html.contains("You are not related to this decision"),
            "{html}"
        );
        // Nothing checked and nothing recorded.
        mine.my_checks.clear();
        mine.my_stances.clear();
        let (_, together) = reads();
        let html = render_status(Some(mine), Some(together), UiLocale::En);
        assert!(
            html.contains(
                "Your understanding: No understanding check yet · Your stance: none recorded"
            ),
            "{html}"
        );
    }

    #[test]
    fn area_status_lines_are_korean_in_the_korean_locale() {
        let (mine, together) = reads();
        let html = render_status(Some(mine), Some(together), UiLocale::Ko);
        for line in [
            "내 이해: 맥락 v7에서 정렬 확인됨 · 내 입장: 미정",
            "내 표명: 동의 (v1) · 합의 아님 — 관련 구성원 2명 중 1명 동의",
        ] {
            assert!(html.contains(line), "{line}: {html}");
        }
        assert!(!html.contains("Your understanding"), "{html}");
    }

    #[component]
    fn ViewHarness(official: bool, items: Option<Vec<ideapot_wire::AttentionItemWire>>) -> Element {
        use_context_provider(|| crate::live_updates::LiveState {
            notification: Signal::new(None),
            epoch: Signal::new(0),
            applied: Signal::new(None),
        });
        let detail_request = use_signal(|| None::<crate::topic_frame::DetailRequest>);
        let marks = crate::attention::use_attention_marks(use_signal(|| 0_u64));
        let attention = crate::attention::AttentionView {
            list: items.map(|items| {
                Rc::new(crate::attention::fixtures::list(
                    Some(ideapot_kernel::Uuid::from_u128(7)),
                    crate::attention::fixtures::immediate(),
                    items,
                ))
            }),
            failed: false,
            announcement: String::new(),
        };
        // The server's six sections of a topic with one uncertainty: nothing
        // for the summary's next actions.
        let mut data = fixtures::topic_data(vec![]);
        data.summary = [
            ("Current purpose", vec!["Ship the pilot"]),
            ("Current judgments", vec![]),
            ("Key evidence", vec![]),
            ("Conditions", vec![]),
            (
                "Disagreements and limits",
                vec!["Unknown cost — Uncertainty"],
            ),
            ("Next actions", vec![]),
        ]
        .into_iter()
        .map(
            |(heading, items)| ideapot_wire::workbench::SummarySectionWire {
                heading: heading.into(),
                items: items
                    .into_iter()
                    .map(|text| ideapot_wire::workbench::SummaryItemWire {
                        text: text.into(),
                        claim_ids: vec![],
                    })
                    .collect(),
            },
        )
        .collect();
        rsx! {
            OverviewView {
                topic_id: "00000000-0000-0000-0000-000000000007".to_owned(),
                data: Rc::new(data),
                cursor: "c1".to_owned(),
                official,
                hydrated: false,
                attention,
                marks,
                onretry: move |()| {},
                detail_request,
            }
        }
    }

    fn render_view(official: bool, items: Option<Vec<ideapot_wire::AttentionItemWire>>) -> String {
        let mut vdom =
            VirtualDom::new_with_props(ViewHarness, ViewHarnessProps { official, items });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn at(html: &str, needle: &str) -> usize {
        html.find(needle)
            .unwrap_or_else(|| panic!("{needle:?} missing in {html}"))
    }

    /// 12.25 S3: the overview's first element is the one ordered list of what
    /// needs the viewer's attention, every item in the server's order (the
    /// home's order for this topic), the first marked as the next step; the
    /// summary and the area states follow, and nothing repeats an item.
    #[test]
    fn the_overview_leads_with_one_ordered_list() {
        use crate::attention::fixtures::item;
        use ideapot_wire::AttentionCategoryWire;
        // The server's order: a re-check (normal) before an important dissent
        // and a newer normal item. The overview keeps it as it came.
        let items = vec![
            item("a", AttentionCategoryWire::ChangesAffectingMe, 1),
            item("b", AttentionCategoryWire::DissentAndPremises, 3),
            item("c", AttentionCategoryWire::ExpertRequests, 2),
        ];
        let html = render_view(false, Some(items));
        assert!(
            html.contains(
                "data-reflected-cursor=\"c1\"><section class=\"attention-list\" aria-labelledby=\"attention-heading\" data-component=\"attention-list\"><h2 id=\"attention-heading\" class=\"type-heading\">Needs your attention</h2>"
            ),
            "the list is the screen's first element: {html}"
        );
        assert_eq!(
            html.matches("data-component=\"attention-list\"").count(),
            1,
            "{html}"
        );
        assert!(!html.contains("data-component=\"next-step\""), "{html}");
        let order = [
            at(&html, "data-component=\"attention-list\""),
            at(&html, "data-component=\"context-summary\""),
            at(&html, "data-component=\"area-status\""),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
        let keys: Vec<usize> = ["a", "b", "c"]
            .iter()
            .map(|letter| {
                let needle = format!("data-item-key=\"{}\"", letter.repeat(64));
                assert_eq!(html.matches(&needle).count(), 1, "{letter}: {html}");
                at(&html, &needle)
            })
            .collect();
        assert!(keys.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
        assert!(keys[2] < order[1], "every item is in the list: {html}");
        // The first item, and only it, is the next step, with the guidance.
        assert_eq!(html.matches("data-next-step=\"true\"").count(), 1, "{html}");
        assert_eq!(
            html.matches("<h3 id=\"next-step-heading\" class=\"type-label\">Next step</h3>")
                .count(),
            1,
            "{html}"
        );
        let mark = at(&html, "data-next-step=\"true\"");
        let guidance = at(&html, "This is guidance, not an order");
        assert!(
            keys[0] < mark && mark < guidance && guidance < keys[1],
            "{html}"
        );
        assert_eq!(html.matches("This is guidance, not an order").count(), 1);
        for gone in [
            "No other actions.",
            "No action is needed from you right now.",
        ] {
            assert!(!html.contains(gone), "{gone}: {html}");
        }
        // The summary's next actions point up to the list, with no fixed
        // actions of their own.
        assert!(
            html.contains(">What to do now is the list at the top of this page.</p>"),
            "{html}"
        );
        assert!(at(&html, "What to do now is the list") > order[1], "{html}");

        // No item: the list says so once, and nothing is the next step.
        let empty = render_view(false, Some(vec![]));
        assert_eq!(
            empty
                .matches("Nothing needs your attention right now.")
                .count(),
            1,
            "{empty}"
        );
        for absent in [
            "data-next-step",
            "Next step",
            "This is guidance",
            "data-item-key",
        ] {
            assert!(!empty.contains(absent), "{absent}: {empty}");
        }
        // One item: it is the next step and the whole list.
        let one = render_view(
            false,
            Some(vec![item("a", AttentionCategoryWire::ExpertRequests, 1)]),
        );
        assert_eq!(one.matches("data-item-key=").count(), 1, "{one}");
        assert_eq!(one.matches("data-next-step=\"true\"").count(), 1, "{one}");
        assert!(!one.contains("Nothing needs your attention"), "{one}");
    }

    #[test]
    fn the_overview_has_no_executions_in_either_view() {
        for official in [false, true] {
            let html = render_view(official, None);
            // Positive control: the overview is drawn, its area states last.
            assert!(
                html.contains("data-component=\"area-status\""),
                "{official}: {html}"
            );
            for absent in [
                "data-component=\"executions\"",
                "executions-heading",
                "execution-list",
                "Register execution",
                "No executions recorded.",
            ] {
                assert!(!html.contains(absent), "{official} {absent}: {html}");
            }
        }
    }
}
