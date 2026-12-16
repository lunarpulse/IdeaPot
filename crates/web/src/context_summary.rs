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
use ideapot_wire::workbench::{ClaimWire, ObjectionWire, SummarySectionCode, TopicWorkbenchWire};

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

/// The index of the server's disagreements section (found by its code, not
/// its place), which the open objections join, when the read has any.
fn objections_section(data: &TopicWorkbenchWire, lines: &ObjectionLines) -> Option<usize> {
    if lines.is_empty() {
        return None;
    }
    data.summary
        .iter()
        .position(|section| section.section == SummarySectionCode::Disagreements)
}

/// The catalog title of a server summary section: the server sends only the
/// code, the screen's language says the words.
pub(crate) fn title_msg(code: SummarySectionCode) -> Msg {
    match code {
        SummarySectionCode::Purpose => Msg::SummaryTitlePurpose,
        SummarySectionCode::Judgments => Msg::SummaryTitleJudgments,
        SummarySectionCode::Evidence => Msg::SummaryTitleEvidence,
        SummarySectionCode::Conditions => Msg::SummaryTitleConditions,
        SummarySectionCode::Disagreements => Msg::SummaryTitleDisagreements,
        SummarySectionCode::NextActions => Msg::SummaryTitleNextActions,
    }
}

/// What an empty server section says, by its code: a judgment is a claim
/// that depends on other claims and key evidence a verified fact, so their
/// empty sections say that rather than "none" beside claims of other kinds.
/// The next actions section is drawn by [`ContextSummary`] itself: what to
/// do now is the attention list.
fn empty_section_text(t: Text, code: SummarySectionCode) -> String {
    match code {
        SummarySectionCode::Judgments => t.get(Msg::SummaryJudgmentsEmpty),
        SummarySectionCode::Evidence => t.get(Msg::SummaryEvidenceEmpty),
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
    // The purpose and the next actions sections are always present; when
    // every other section is empty they are replaced by one empty state
    // instead of one sentence each. The open objections make their section
    // not empty. An empty next actions section says where what to do now
    // is: the list at the top of the overview.
    let outer = |code: SummarySectionCode| {
        matches!(
            code,
            SummarySectionCode::Purpose | SummarySectionCode::NextActions
        )
    };
    let nothing_between = data
        .summary
        .iter()
        .enumerate()
        .filter(|(_, section)| !outer(section.section))
        .all(|(index, section)| section.items.is_empty() && objections_at != Some(index));
    rsx! {
        section {
            class: "context-summary section stack",
            "data-component": "context-summary",
            "aria-labelledby": "context-summary-heading",
            h2 { id: "context-summary-heading", class: "type-heading", "{t.get(Msg::ContextSummaryHeading)}" }
            p { class: "type-meta", "{t.get(Msg::ContextSummaryNote)}" }
            for (index , section) in data.summary.iter().enumerate() {
                if !(nothing_between && !outer(section.section)) {
                    div { key: "{index}", class: "context-summary__section",
                        h3 { class: "type-heading", "{t.get(title_msg(section.section))}" }
                        if section.items.is_empty() && objections_at != Some(index) {
                            if section.section == SummarySectionCode::NextActions && current == Area::Overview {
                                EmptyState { text: t.get(Msg::SummaryActionsAbove).into_owned() }
                            } else if section.section == SummarySectionCode::NextActions {
                                p {
                                    crate::topic_links::InAppLink {
                                        id: "summary-actions-link".to_owned(),
                                        class: "link-control".to_owned(),
                                        href: crate::topic_links::area_path(&topic, Area::Overview),
                                        "{t.get(Msg::SummaryActionsOnOverview)}"
                                    }
                                }
                            } else {
                                EmptyState { text: empty_section_text(t, section.section) }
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
                    text: if data.claims.is_empty() && data.invariants.is_empty() && data.relations.is_empty() && data.materials.is_empty() && data.pending_deletions.is_empty() {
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
            (SummarySectionCode::Purpose, vec![item("Ship the pilot")]),
            (
                SummarySectionCode::Judgments,
                if judgment {
                    vec![item("Pilot scales — Verified fact")]
                } else {
                    vec![]
                },
            ),
            (SummarySectionCode::Evidence, vec![]),
            (SummarySectionCode::Conditions, vec![]),
            (
                SummarySectionCode::Disagreements,
                vec![item("Unknown cost — Uncertainty")],
            ),
            (SummarySectionCode::NextActions, vec![]),
        ]
        .into_iter()
        .map(|(section, items)| SummarySectionWire { section, items })
        .collect();
        data
    }

    /// Every code renders its English and its Korean title, and no other
    /// language's.
    #[test]
    fn every_code_renders_its_title_in_both_languages() {
        let english = [
            "Current purpose",
            "Current judgments",
            "Key evidence",
            "Conditions",
            "Disagreements and limits",
            "Next actions",
        ];
        let korean = [
            "현재 목적",
            "현재 판단",
            "핵심 근거",
            "조건",
            "이견과 한계",
            "다음 행동",
        ];
        assert_eq!(SummarySectionCode::ALL.len(), 6);
        let en = render(data(true), Area::Overview, UiLocale::En);
        let ko = render(data(true), Area::Overview, UiLocale::Ko);
        for ((code, en_title), ko_title) in SummarySectionCode::ALL.iter().zip(english).zip(korean)
        {
            assert_eq!(Text::new(UiLocale::En).get(title_msg(*code)), en_title);
            assert_eq!(Text::new(UiLocale::Ko).get(title_msg(*code)), ko_title);
            assert!(en.contains(&format!(">{en_title}</h3>")), "{en}");
            assert!(!en.contains(&format!(">{ko_title}</h3>")), "{en}");
            assert!(ko.contains(&format!(">{ko_title}</h3>")), "{ko}");
            assert!(!ko.contains(&format!(">{en_title}</h3>")), "{ko}");
        }
    }

    /// The open objections join the disagreements section found by its
    /// code, wherever the server puts it.
    #[test]
    fn disagreements_found_by_code_not_position() {
        let mut moved = data(false);
        let at = moved
            .summary
            .iter()
            .position(|s| s.section == SummarySectionCode::Disagreements)
            .unwrap();
        let disagreements = moved.summary.remove(at);
        moved.summary.insert(1, disagreements);
        let lines = ObjectionLines {
            inaccessible: 1,
            ..Default::default()
        };
        assert_eq!(objections_section(&moved, &lines), Some(1));
        assert_eq!(objections_section(&data(false), &lines), Some(4));
    }

    /// A read without a disagreements section still renders, and the open
    /// objections have no section to join.
    #[test]
    fn missing_disagreements_section_renders() {
        let mut without = data(true);
        without
            .summary
            .retain(|s| s.section != SummarySectionCode::Disagreements);
        let lines = ObjectionLines {
            inaccessible: 1,
            ..Default::default()
        };
        assert_eq!(objections_section(&without, &lines), None);
        let html = render(without, Area::Overview, UiLocale::En);
        assert!(html.contains(">Current purpose</h3>"), "{html}");
        assert!(!html.contains(">Disagreements and limits</h3>"), "{html}");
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
