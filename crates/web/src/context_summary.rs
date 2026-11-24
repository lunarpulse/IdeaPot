//! The context-summary: the server's deterministic summary of the content the
//! viewer may access, shown first on the overview, evidence and claims,
//! understanding and decision screens. It shows the server's sections and
//! items in their order and words (nothing is filtered, and each item's claim
//! links go to the claim's record), then, under the disagreements section,
//! the open objections of the same read from the catalog: each one the viewer
//! may see whole with a link to its claim, and those that cite evidence the
//! viewer cannot access only as their number (AD-8).

use std::rc::Rc;

use dioxus::prelude::*;
use ideapot_wire::workbench::{ClaimWire, ObjectionWire, TopicWorkbenchWire};

use crate::claim_record::claim_title;
use crate::controls::EmptyState;
use crate::i18n::{use_text, Msg, Text};
use crate::topic_links::TopicLink;
use crate::workspace_nav::Area;

/// The sentence of an open objection (under review or unresolved) on a claim,
/// as the summary and the official view's open points say it; `None` for a
/// settled one.
pub(crate) fn open_objection_text(
    t: Text,
    claim: &ClaimWire,
    objection: &ObjectionWire,
) -> Option<String> {
    let status = match objection.status.as_str() {
        crate::machine_text::OBJECTION_REVIEWING => t.get(Msg::ObjectionUnderReview).into_owned(),
        crate::machine_text::OBJECTION_UNRESOLVED => t.get(Msg::ObjectionUnresolved).into_owned(),
        _ => return None,
    };
    Some(
        t.get(Msg::PointObjection {
            h: objection.raised_by.clone(),
            body: claim.body.clone(),
            status,
        })
        .into_owned(),
    )
}

/// The open objections of the read, in the server's claim and objection
/// order: those the viewer may see whole (the claim and the sentence), and
/// the number of those that cite evidence the viewer cannot access, which
/// are never named.
#[derive(Default)]
struct ObjectionLines {
    shown: Vec<(ideapot_kernel::Uuid, String)>,
    inaccessible: u32,
}

impl ObjectionLines {
    fn is_empty(&self) -> bool {
        self.shown.is_empty() && self.inaccessible == 0
    }
}

fn objection_lines(t: Text, data: &TopicWorkbenchWire) -> ObjectionLines {
    let mut lines = ObjectionLines::default();
    for claim in &data.claims {
        for objection in &claim.objections {
            let Some(text) = open_objection_text(t, claim, objection) else {
                continue;
            };
            if objection.inaccessible_evidence_count > 0 {
                lines.inaccessible = lines.inaccessible.saturating_add(1);
            } else {
                lines.shown.push((claim.claim_id, text));
            }
        }
    }
    lines
}

/// The index of the server's disagreements section, which the open
/// objections join, when the read has any.
fn objections_section(data: &TopicWorkbenchWire, lines: &ObjectionLines) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    data.summary
        .iter()
        .position(|section| section.heading == crate::machine_text::SUMMARY_DISAGREEMENTS)
}

/// What an empty server section says, by its place in the server's fixed
/// order (`summarize` in `crates/application/src/services/workbench.rs`:
/// purpose, current judgments, key evidence, conditions, disagreements and
/// limits, next actions): a judgment is a claim that depends on other claims
/// and key evidence a verified fact, so their empty sections say that rather
/// than "none" beside claims of other kinds. The last section (next actions)
/// is drawn by [`ContextSummary`] itself: what to do now is the attention list.
fn empty_section_text(t: Text, index: usize) -> String {
    match index {
        1 => t.get(Msg::SummaryJudgmentsEmpty),
        2 => t.get(Msg::SummaryEvidenceEmpty),
        _ => t.get(Msg::EmptyNone),
    }
    .into_owned()
}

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
    let lines = objection_lines(t, &data);
    let objections_at = objections_section(&data, &lines);
    // The first section is the purpose and the last the next actions, both
    // always present; when every section between them is empty they are
    // replaced by one empty state instead of one sentence each. The open
    // objections make their section not empty. An empty next actions section
    // says where what to do now is: the list at the top of the overview.
    let last = data.summary.len().saturating_sub(1);
    let nothing_between = data
        .summary
        .iter()
        .enumerate()
        .filter(|(index, _)| *index != 0 && *index != last)
        .all(|(index, section)| section.items.is_empty() && objections_at != Some(index));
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
                        if section.items.is_empty() && objections_at != Some(index) {
                            if index == last && current == Area::Overview {
                                EmptyState { text: t.get(Msg::SummaryActionsAbove).into_owned() }
                            } else if index == last {
                                p {
                                    crate::topic_links::InAppLink {
                                        id: "summary-actions-link".to_owned(),
                                        class: "link-control".to_owned(),
                                        href: crate::topic_links::area_path(&topic, Area::Overview),
                                        "{t.get(Msg::SummaryActionsOnOverview)}"
                                    }
                                }
                            } else {
                                EmptyState { text: empty_section_text(t, index) }
                            }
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
                        if objections_at == Some(index) {
                            for (claim_id , text) in &lines.shown {
                                p { "{text}" }
                                TopicLink {
                                    topic_id: topic.clone(),
                                    anchor: crate::form::record_anchor("claim", claim_id),
                                    current,
                                    "{t.get(Msg::ViewClaim(claim_title(t, &data.claims, *claim_id)))}"
                                }
                            }
                            if lines.inaccessible > 0 {
                                p { {t.get(Msg::SummaryObjectionsInaccessible { count: lines.inaccessible }).into_owned()} }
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

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use ideapot_wire::workbench::{SummaryItemWire, SummarySectionWire};
    use ideapot_wire::UiLocale;

    #[component]
    fn Harness(data: TopicWorkbenchWire, current: Area, locale: UiLocale) -> Element {
        use_context_provider(|| locale);
        rsx! { ContextSummary { data: Rc::new(data), current, related_members: false } }
    }

    fn render(data: TopicWorkbenchWire, current: Area, locale: UiLocale) -> String {
        let mut vdom = VirtualDom::new_with_props(
            Harness,
            HarnessProps {
                data,
                current,
                locale,
            },
        );
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    /// The server's six sections: an uncertainty and nothing else (no claim
    /// others depend on, no verified fact, nothing to review).
    fn data(judgment: bool) -> TopicWorkbenchWire {
        let mut data = crate::form::tests::fixtures::topic_data(vec![]);
        let item = |text: &str| SummaryItemWire {
            text: text.into(),
            claim_ids: vec![],
        };
        data.summary = [
            ("Current purpose", vec![item("Ship the pilot")]),
            (
                "Current judgments",
                if judgment {
                    vec![item("Pilot scales — Verified fact")]
                } else {
                    vec![]
                },
            ),
            ("Key evidence", vec![]),
            ("Conditions", vec![]),
            (
                "Disagreements and limits",
                vec![item("Unknown cost — Uncertainty")],
            ),
            ("Next actions", vec![]),
        ]
        .into_iter()
        .map(|(heading, items)| SummarySectionWire {
            heading: heading.into(),
            items,
        })
        .collect();
        data
    }

    /// The part of `html` from the section headed `from` to the next one.
    fn section<'a>(html: &'a str, from: &str) -> &'a str {
        let start = html
            .find(&format!(">{from}</h3>"))
            .unwrap_or_else(|| panic!("{from} missing in {html}"));
        let rest = &html[start + from.len() + 6..];
        &rest[..rest.find("</h3>").unwrap_or(rest.len())]
    }

    /// D3b (12.25): an empty judgments or key evidence section beside other
    /// claims says what the section holds, not "None yet"; the next actions
    /// say where what to do now is (the list above on the overview, a link
    /// to it elsewhere). Other empty sections keep "None yet".
    #[test]
    fn empty_judgments_and_evidence_say_what_they_mean() {
        let judgments = "No claim is used as a judgment yet: a judgment is a claim that depends on other claims, linked with Depends on.";
        let evidence = "No claim is marked as a verified fact yet.";
        let above = "What to do now is the list at the top of this page.";
        let link = "See what to do now on the overview";
        let html = render(data(false), Area::Overview, UiLocale::En);
        assert!(
            section(&html, "Current judgments").contains(&format!(">{judgments}</p>")),
            "{html}"
        );
        assert!(
            section(&html, "Key evidence").contains(&format!(">{evidence}</p>")),
            "{html}"
        );
        // Positive control: another empty section keeps the general sentence.
        assert!(
            section(&html, "Conditions").contains(">None yet</p>"),
            "{html}"
        );
        assert_eq!(html.matches("None yet").count(), 1, "{html}");
        assert!(
            section(&html, "Next actions").contains(&format!(">{above}</p>")),
            "{html}"
        );
        assert!(!html.contains(link), "{html}");
        // Another screen links to the overview's list instead.
        let elsewhere = render(data(false), Area::Evidence, UiLocale::En);
        let actions = section(&elsewhere, "Next actions");
        assert!(
            actions.contains(&format!(
                "<a id=\"summary-actions-link\" class=\"link-control\" href=\"/topic/{}\">{link}</a>",
                ideapot_kernel::Uuid::from_u128(7)
            )),
            "{elsewhere}"
        );
        assert!(!elsewhere.contains(above), "{elsewhere}");
        // A section with an item says no empty sentence.
        let html = render(data(true), Area::Overview, UiLocale::En);
        assert!(!html.contains(judgments), "{html}");
        assert!(html.contains(evidence), "{html}");
        // Korean: the same sentences from the catalog, no English left.
        for current in [Area::Overview, Area::Evidence] {
            let korean = render(data(false), current, UiLocale::Ko);
            for msg in [Msg::SummaryJudgmentsEmpty, Msg::SummaryEvidenceEmpty]
                .into_iter()
                .chain(if current == Area::Overview {
                    Some(Msg::SummaryActionsAbove)
                } else {
                    Some(Msg::SummaryActionsOnOverview)
                })
            {
                // The page escapes an apostrophe (`'의존'`).
                let (ko, en) = (
                    Text::new(UiLocale::Ko)
                        .get(msg.clone())
                        .replace('\'', "&#39;"),
                    Text::new(UiLocale::En).get(msg.clone()).into_owned(),
                );
                assert!(korean.contains(&ko), "{msg:?}: {korean}");
                assert!(!korean.contains(&en), "{msg:?}: {korean}");
            }
        }
    }
}
