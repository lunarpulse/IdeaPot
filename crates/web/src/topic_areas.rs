//! The understanding and stance screen and the decision screen of a topic.
//! The understanding screen puts the context-summary and the evidence the
//! judgment relies on above its panel; the decision screen puts its panel
//! (the change, the wording, the member's statement, the members, the
//! officialization) first and the summary, never folded, with the evidence
//! below it on the same screen (12.25). The panels are mounted as they are:
//! their own structure, wording and member states are not part of this
//! screen.

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::workbench::{ClaimWire, TopicWorkbenchWire};

use crate::claim_record::ClaimRecord;
use crate::context_header::{ContentView, TopicContext};
use crate::context_summary::ContextSummary;
use crate::controls::{DetailDisclosure, EmptyState};
use crate::i18n::{use_text, Msg};
use crate::topic_frame::{use_hydrated, AreaPending, TopicFrameState};
use crate::workspace_nav::Area;

/// The summary and, closed by default, the claims and objections the judgment
/// relies on, shown in place. The access limit stays in the closed
/// disclosure's summary line, and the summary above it keeps the disagreements,
/// conditions and uncertainty, so closing it hides nothing that must be seen.
/// A link to a claim or an objection (the address fragment, or a request from
/// the private AI) opens the disclosure and scrolls to the record; opening and
/// closing never touch the panel below.
#[component]
pub(crate) fn ReliedEvidence(
    data: Rc<TopicWorkbenchWire>,
    current: Area,
    reload: u64,
    selected_objection: Signal<Option<Uuid>>,
    mut detail_request: Signal<Option<crate::topic_frame::DetailRequest>>,
    /// The claims the current decision wording links as premises (the decision
    /// screen only): they come first, the topic's other claims below them.
    #[props(default)]
    premises: Vec<Uuid>,
) -> Element {
    let t = use_text();
    use_effect(crate::section_scroll::reveal_fragment_in_relied_evidence);
    use_effect(move || {
        let Some(request) = detail_request() else {
            return;
        };
        let target = request.target;
        if target.starts_with("claim-") || target.starts_with("objection-") {
            crate::section_scroll::reveal_record_in_relied_evidence(&target);
            detail_request.set(None);
        }
    });
    let note = (data.inaccessible_evidence_count > 0).then(|| {
        t.get(Msg::InaccessibleEvidence(data.inaccessible_evidence_count))
            .into_owned()
    });
    let (relied, others) = if current == Area::Decision {
        relied_split(&data.claims, &premises)
    } else {
        (Vec::new(), data.claims.iter().collect())
    };
    let summary = if !relied.is_empty() {
        Msg::ReliedPremises {
            count: relied.len(),
        }
    } else if current == Area::Decision {
        Msg::EvidenceOnTopic {
            count: data.claims.len(),
        }
    } else {
        Msg::EvidenceReliedOn(data.claims.len())
    };
    let cites_a_material = data.claims.iter().any(|claim| {
        claim.evidence.iter().any(|citation| {
            data.materials
                .iter()
                .any(|material| material.material_id == citation.material_id)
        })
    });
    let others_summary = t
        .get(Msg::OtherClaims {
            count: others.len(),
        })
        .into_owned();
    rsx! {
        ContextSummary { data: data.clone(), current, related_members: false }
        DetailDisclosure {
            id: "relied-evidence".to_owned(),
            summary: t.get(summary).into_owned(),
            note,
            if data.claims.is_empty() {
                EmptyState { text: t.get(Msg::EmptyNone).into_owned() }
            }
            // <12.29> One material gloss for the citations (`title vN`) below.
            if cites_a_material {
                p { class: "type-meta", "data-gloss": "material", "{t.get(Msg::MaterialVersionGloss)}" }
            }
            if !relied.is_empty() {
                ul { class: "claim-list item-list",
                    for claim in relied.iter() {
                        ClaimRecord {
                            key: "{claim.claim_id}",
                            data: data.clone(),
                            claim: (*claim).clone(),
                            current,
                            readonly: true,
                            reload,
                            selected_objection,
                        }
                    }
                }
                if !others.is_empty() {
                    DetailDisclosure {
                        id: "other-evidence".to_owned(),
                        summary: others_summary,
                        ul { class: "claim-list item-list",
                            for claim in others.iter() {
                                ClaimRecord {
                                    key: "{claim.claim_id}",
                                    data: data.clone(),
                                    claim: (*claim).clone(),
                                    current,
                                    readonly: true,
                                    reload,
                                    selected_objection,
                                }
                            }
                        }
                    }
                }
            } else if !others.is_empty() {
                ul { class: "claim-list item-list",
                    for claim in others.iter() {
                        ClaimRecord {
                            key: "{claim.claim_id}",
                            data: data.clone(),
                            claim: (*claim).clone(),
                            current,
                            readonly: true,
                            reload,
                            selected_objection,
                        }
                    }
                }
            }
        }
    }
}

/// The topic's claims under the decision screen's relied-on evidence: the
/// ones the decision wording links as premises, in recorded order, and the
/// rest. A decision whose premises are none of the claims read (or has none)
/// relies on nothing here: every claim stays below the one summary.
pub(crate) fn relied_split<'a>(
    claims: &'a [ClaimWire],
    premises: &[Uuid],
) -> (Vec<&'a ClaimWire>, Vec<&'a ClaimWire>) {
    let (relied, others): (Vec<&ClaimWire>, Vec<&ClaimWire>) = claims
        .iter()
        .partition(|claim| premises.contains(&claim.claim_id));
    if relied.is_empty() {
        (Vec::new(), others)
    } else {
        (relied, others)
    }
}

/// `/topics/:topic_id/understanding`.
#[component]
pub(crate) fn UnderstandingArea(topic_id: String) -> Element {
    let state = use_context::<TopicFrameState>();
    let hydrated = use_hydrated();
    // A document load or a router move to an address with a fragment.
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let Some(snapshot) = state.workbench.snapshot() else {
        return rsx! { AreaPending {} };
    };
    rsx! {
        section {
            class: "section stack",
            "data-area": "understanding",
            "data-hydrated": "{hydrated}",
            "data-reflected-cursor": "{snapshot.cursor}",
            ReliedEvidence {
                data: snapshot.data.clone(),
                current: Area::Understanding,
                reload: snapshot.reload,
                selected_objection: state.selected_objection,
                detail_request: state.detail_request,
            }
            crate::understanding::TopicUnderstanding { key: "understanding-{topic_id}" }
        }
    }
}

/// `/topics/:topic_id/decision`: the decision panel first, then the summary
/// and the relied-on evidence. The official view shows the official content
/// in place of the summary and the evidence (hidden, never unmounted); the
/// decision panel is the same in both.
#[component]
pub(crate) fn DecisionArea(topic_id: String) -> Element {
    let official_text = crate::i18n::use_text();
    let state = use_context::<TopicFrameState>();
    let context = use_context::<TopicContext>();
    let hydrated = use_hydrated();
    // A document load or a router move to an address with a fragment.
    use_effect(crate::section_scroll::scroll_to_location_hash_when_drawn);
    let Some(snapshot) = state.workbench.snapshot() else {
        return rsx! { AreaPending {} };
    };
    let official = (context.view)() == ContentView::Official;
    // The claims the current decision wording relies on, from the frame's
    // agreement read; none until it is read.
    let premises: Vec<Uuid> = state
        .agreement
        .snapshot()
        .and_then(|read| {
            read.data.decision.as_ref().map(|decision| {
                decision
                    .premises
                    .iter()
                    .map(|premise| premise.claim_id)
                    .collect()
            })
        })
        .unwrap_or_default();
    rsx! {
        section {
            class: "section stack",
            "data-area": "decision",
            "data-hydrated": "{hydrated}",
            "data-reflected-cursor": "{snapshot.cursor}",
            if official {
                crate::official::OfficialContent {
                    key: "official-{topic_id}",
                    topic_id: topic_id.clone(),
                    points: crate::official::open_points(&snapshot.data, official_text),
                    detail_request: state.detail_request,
                    // The decision panel below carries the screen's wording gloss.
                    gloss: false,
                }
            }
            crate::agreement::TopicAgreement {
                key: "agreement-{topic_id}",
                private_session: state.assistant.session,
            }
            // Exploration content is hidden in the official view, never
            // unmounted: the decision panel's premise links name claims in it.
            div { hidden: official,
                ReliedEvidence {
                    data: snapshot.data.clone(),
                    current: Area::Decision,
                    reload: snapshot.reload,
                    selected_objection: state.selected_objection,
                    detail_request: state.detail_request,
                    premises,
                }
            }
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use crate::form::tests::fixtures;
    use crate::member_states::tests::{agreement, decision, member};
    use crate::test_support::{render_topic_area, FrameReads, TopicArea, TopicRender};
    use ideapot_wire::UiLocale;

    fn at(html: &str, needle: &str) -> usize {
        html.find(needle)
            .unwrap_or_else(|| panic!("{needle:?} missing in {html}"))
    }

    fn decision_area(official: bool) -> String {
        let mut read = agreement(vec![member("owner", true), member("observer", false)]);
        read.decision = Some(decision());
        render_topic_area(
            TopicArea::Decision,
            fixtures::topic_data(vec![fixtures::claim(1, 2)]),
            FrameReads {
                agreement: Some(read),
                ..FrameReads::default()
            },
            UiLocale::En,
            TopicRender {
                official,
                ..TopicRender::default()
            },
        )
    }

    #[test]
    fn the_decision_area_puts_its_panel_before_the_summary_and_the_evidence() {
        let html = decision_area(false);
        // The wording and the member's statement come first; the summary
        // follows on the same screen, not folded, then the evidence.
        let order = [
            at(&html, "data-component=\"consensus-panel\""),
            at(&html, "id=\"decision-wording\""),
            at(&html, "id=\"record-statement-toggle\""),
            at(&html, "data-component=\"context-summary\""),
            at(&html, "id=\"relied-evidence\""),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{html}");
        assert!(
            html.contains("<div><section class=\"context-summary section stack\""),
            "the summary is not folded: {html}"
        );
        let before = &html[..at(&html, "data-component=\"context-summary\"")];
        assert_eq!(
            before.matches("<details").count(),
            before.matches("</details>").count(),
            "the summary is inside no disclosure: {html}"
        );
        // The official view shows its content first and keeps the summary and
        // the evidence mounted, hidden, below the panel.
        let official = decision_area(true);
        let order = [
            at(&official, "data-component=\"official-content\""),
            at(&official, "data-component=\"consensus-panel\""),
            at(
                &official,
                "<div hidden=true><section class=\"context-summary section stack\"",
            ),
            at(&official, "id=\"relied-evidence\""),
        ];
        assert!(order.windows(2).all(|pair| pair[0] < pair[1]), "{official}");
        // One wording gloss per screen, official view or not: the panel's.
        for html in [&html, &official] {
            assert_eq!(html.matches("data-gloss=\"wording\"").count(), 1, "{html}");
        }
    }
}
