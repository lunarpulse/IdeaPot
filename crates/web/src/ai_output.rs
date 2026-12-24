// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! How the private AI's output is drawn wherever it appears: an answer in the
//! panel, a summary, a shared answer, an earlier answer one may reuse, a
//! breadth and depth result. The order of an answer is fixed: the notice that
//! some perspectives are missing comes first (EXPERIENCE State Patterns), then
//! the count of evidence the member cannot see, the mark that the text was
//! generated, and the sections. An answer whose evidence changed is history:
//! the reasons come first and the answer itself is folded away.

use dioxus::prelude::*;
use ideapot_wire::{
    AiAnswerWire, AiStaleReasonWire, PartialPerspectiveWire, PerspectiveKindWire,
    PerspectiveTargetWire,
};

use crate::i18n::{use_text, Msg};

/// The catalog sentence of a facilitation mode the server stored (a closed
/// set of tokens); `None` for a mode this client does not know.
pub(crate) fn facilitation_mode(mode: &str) -> Option<Msg> {
    match mode {
        "clarification" => Some(Msg::ModeClarification),
        "conflict_detection" => Some(Msg::ModeConflictDetection),
        "minority_views" => Some(Msg::ModeMinorityViews),
        "insight_generation" => Some(Msg::ModeInsightGeneration),
        "socratic" => Some(Msg::ModeSocratic),
        _ => None,
    }
}

/// The wording of one stale cause; shared by every AI output notice.
pub(crate) fn stale_reason_label(reason: AiStaleReasonWire) -> Msg {
    match reason {
        AiStaleReasonWire::EvidenceRevised => Msg::StaleEvidenceRevised,
        AiStaleReasonWire::SourceWithdrawn => Msg::StaleSourceWithdrawn,
        AiStaleReasonWire::OriginalLocationUnavailable => Msg::StaleOriginalLocation,
        AiStaleReasonWire::DependsOnStaleAnswer => Msg::StaleDependsOnStale,
        AiStaleReasonWire::ClaimCorrected => Msg::StaleClaimCorrected,
        AiStaleReasonWire::InvariantRevised => Msg::StaleInvariantRevised,
        AiStaleReasonWire::SourceDeletionRequested => Msg::StaleSourceDeletionRequested,
    }
}

/// The records an answer did not reflect, by kind and with a link to each (a
/// link to another screen moves through the frame, not the document). The
/// symbol is the stylesheet's, so it is neither text nor announced.
#[component]
pub(crate) fn PartialPerspectiveNotice(
    perspective: PartialPerspectiveWire,
    onfollow: EventHandler<String>,
) -> Element {
    let t = use_text();
    if perspective.missing.is_empty() {
        return rsx! {};
    }
    let scope = try_use_context::<crate::topic_links::AnchorScope>();
    let mut counts = [0usize; 5];
    let mut links = Vec::with_capacity(perspective.missing.len());
    for missing in &perspective.missing {
        let index = match missing.kind {
            PerspectiveKindWire::UnresolvedDissent => 0,
            PerspectiveKindWire::Condition => 1,
            PerspectiveKindWire::Uncertainty => 2,
            PerspectiveKindWire::Objection => 3,
            PerspectiveKindWire::SourceNotSent => 4,
        };
        counts[index] += 1;
        let n = counts[index];
        let label = match index {
            0 => Msg::PartialViewDissent { n },
            1 => Msg::PartialViewCondition { n },
            2 => Msg::PartialViewUncertainty { n },
            3 => Msg::PartialViewObjection { n },
            _ => Msg::PartialViewSourceNotSent { n },
        };
        let anchor = match &missing.target {
            PerspectiveTargetWire::Claim { id } => crate::form::record_anchor_of("claim", id),
            PerspectiveTargetWire::Invariant { id } => {
                crate::form::record_anchor_of("invariant", id)
            }
            PerspectiveTargetWire::Objection { id } => {
                crate::form::record_anchor_of("objection", id)
            }
            PerspectiveTargetWire::Disputes { from, to } => {
                crate::workbench::relation_anchor(crate::machine_text::RELATION_DISPUTES, from, to)
            }
        };
        let href = match &scope {
            Some(scope) => scope.href(&anchor),
            None => format!("#{anchor}"),
        };
        links.push((href, t.get(label).into_owned(), anchor));
    }
    let summary = counts
        .into_iter()
        .enumerate()
        .filter(|(_, count)| *count > 0)
        .map(|(index, count)| {
            let kind = match index {
                0 => Msg::PartialCountDissent { count },
                1 => Msg::PartialCountCondition { count },
                2 => Msg::PartialCountUncertainty { count },
                3 => Msg::PartialCountObjection { count },
                _ => Msg::PartialCountSourceNotSent { count },
            };
            t.get(kind).into_owned()
        })
        .collect::<Vec<_>>()
        .join(", ");
    rsx! {
        div { "data-component": "partial-perspective", class: "partial-perspective",
            p { class: "partial-perspective__symbol", "{t.get(Msg::PartialMissing)}" }
            p { {t.get(Msg::PartialRecordsNotReflected { summary }).into_owned()} }
            div { class: "action-row",
                for (index, (href, label, anchor)) in links.iter().enumerate() {
                    a {
                        key: "{index}",
                        class: "link-control",
                        href: "{href}",
                        onclick: {
                            let target = anchor.clone();
                            let moves_screen = !href.starts_with('#');
                            move |event: MouseEvent| {
                                // A modified click keeps the browser's own behavior.
                                if !event.modifiers().is_empty() {
                                    return;
                                }
                                // A link to another screen moves through the frame, not the document.
                                if moves_screen {
                                    event.prevent_default();
                                }
                                onfollow.call(target.clone())
                            }
                        },
                        "{label}"
                    }
                }
            }
        }
    }
}

/// Why an output is history: one line per cause, then what history cannot be
/// used for.
#[component]
pub(crate) fn StaleNotice(reasons: Vec<AiStaleReasonWire>) -> Element {
    let t = use_text();
    if reasons.is_empty() {
        return rsx! {};
    }
    let note = t.get(
        if reasons.contains(&AiStaleReasonWire::SourceDeletionRequested) {
            Msg::StaleSourceDeletionNote
        } else {
            Msg::StaleNote
        },
    );
    rsx! {
        div { "data-component": "ai-stale", role: "status", class: "ai-stale",
            for reason in reasons {
                p { "{t.get(stale_reason_label(reason))}" }
            }
            p { "{note}" }
        }
    }
}

/// The shared head of a private AI draft (key questions, wording): the mark
/// that an AI generated it, then what it was made from and what it was not
/// given, always before any editable review. The caller says each note.
#[component]
pub(crate) fn DraftProvenance(
    kind: &'static str,
    marker: Msg,
    marker_component: &'static str,
    notes: Vec<String>,
) -> Element {
    let marker = use_text().get(marker);
    rsx! {
        div { "data-component": "draft-provenance", "data-draft": "{kind}", class: "stack-tight",
            p { "data-component": "{marker_component}", class: "ai-generated-notice",
                "{marker}"
            }
            for (index, note) in notes.iter().enumerate() {
                p { key: "{index}", class: "type-meta", "{note}" }
            }
        }
    }
}

/// An answer: current, or history (reasons first, the answer folded away).
#[component]
pub(crate) fn SharingAnswer(answer: AiAnswerWire, onfollow: EventHandler<String>) -> Element {
    let t = use_text();
    // An answer that holds no text has nothing to fold away: the reasons
    // alone are shown. That is a withheld answer of either form: one whose
    // original has a deletion request, and the same one read by someone who
    // may not ask about it, which reads like any output whose source is gone.
    let withheld = answer
        .stale
        .contains(&AiStaleReasonWire::SourceDeletionRequested)
        || (!answer.stale.is_empty()
            && answer.evidence.is_empty()
            && answer.hypotheses.is_empty()
            && answer.unknowns.is_empty()
            && answer.follow_up.is_none()
            && answer.inaccessible_evidence_count == 0
            && answer.partial_perspective == PartialPerspectiveWire::default());
    rsx! {
        StaleNotice { reasons: answer.stale.clone() }
        if withheld {
        } else if answer.stale.is_empty() {
            AnswerBody { answer, onfollow }
        } else {
            details { class: "detail-disclosure", "data-component": "detail-disclosure",
                summary { class: "detail-disclosure__summary",
                    span { "aria-hidden": "true", class: "detail-disclosure__glyph", "▸" }
                    span { class: "detail-disclosure__text", "{t.get(Msg::HistoricalEvidenceChanged)}" }
                }
                div { class: "detail-disclosure__body", AnswerBody { answer, onfollow } }
            }
        }
    }
}

#[component]
fn AnswerBody(answer: AiAnswerWire, onfollow: EventHandler<String>) -> Element {
    let t = use_text();
    rsx! {
        PartialPerspectiveNotice { perspective: answer.partial_perspective.clone(), onfollow }
        if answer.inaccessible_evidence_count > 0 {
            p { {t.get(Msg::AnswerOmittedEvidence { count: answer.inaccessible_evidence_count }).into_owned()} }
        }
        p { "data-component": "ai-generated-notice", class: "ai-generated-notice",
            "{t.get(Msg::AiGeneratedMarker)}"
        }
        div { class: "answer-section",
            h4 { "{t.get(Msg::AnswerEvidence)}" }
            for (index, text) in answer.evidence.iter().enumerate() {
                p { key: "e-{index}", class: "pre-wrap", "{text}" }
            }
            h4 { "{t.get(Msg::AnswerHypotheses)}" }
            for (index, text) in answer.hypotheses.iter().enumerate() {
                p { key: "h-{index}", class: "pre-wrap", "{text}" }
            }
            h4 { "{t.get(Msg::AnswerUnknowns)}" }
            for (index, text) in answer.unknowns.iter().enumerate() {
                p { key: "u-{index}", class: "pre-wrap", "{text}" }
            }
            if let Some(follow_up) = &answer.follow_up {
                h4 { "{t.get(Msg::AnswerFollowUp)}" }
                p { class: "pre-wrap", "{follow_up.question}" }
                p { "{follow_up.reason}" }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use ideapot_wire::{
        MissingPerspectiveWire, PartialPerspectiveWire, PerspectiveKindWire, PerspectiveTargetWire,
    };
    use uuid::Uuid;

    use super::*;
    use crate::form::record_anchor;
    use crate::workbench::relation_anchor;

    fn render_notice(missing: Vec<MissingPerspectiveWire>) -> String {
        fn notice(missing: Vec<MissingPerspectiveWire>) -> Element {
            rsx! {
                PartialPerspectiveNotice {
                    perspective: PartialPerspectiveWire {
                        input_budget: Some(1_000),
                        missing,
                    },
                    onfollow: |_| {},
                }
            }
        }
        let mut vdom = VirtualDom::new_with_props(notice, missing);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn omitted_objection_links_to_record_without_calling_it_unresolved() {
        let id = Uuid::from_u128(12);
        let html = render_notice(vec![MissingPerspectiveWire {
            kind: PerspectiveKindWire::Objection,
            target: PerspectiveTargetWire::Objection { id: id.to_string() },
        }]);
        assert!(html.contains("Records not reflected in this answer: 1 objection."));
        assert!(html.contains(&format!(
            "href=\"#{}\">View objection 1</a>",
            record_anchor("objection", &id)
        )));
        assert!(!html.contains(&id.to_string()));
        assert!(!html.contains("unresolved"));
    }

    #[test]
    fn partial_perspective_notice_pluralizes_omits_zero_kinds_and_numbers_links_per_kind() {
        let c1 = Uuid::from_u128(1);
        let u1 = Uuid::from_u128(2);
        let i1 = Uuid::from_u128(3);
        let html = render_notice(vec![
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::Condition,
                target: PerspectiveTargetWire::Claim { id: c1.to_string() },
            },
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::Uncertainty,
                target: PerspectiveTargetWire::Claim { id: u1.to_string() },
            },
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::Condition,
                target: PerspectiveTargetWire::Invariant { id: i1.to_string() },
            },
        ]);

        assert!(html.contains("Some perspectives are missing."));
        // The symbol is the stylesheet's (`::before`): no glyph is text, and
        // the line that carries it says so by its class.
        assert!(html.contains("data-component=\"partial-perspective\""));
        assert!(html.contains("class=\"partial-perspective__symbol\""));
        assert!(!html.contains('◐'));
        assert!(html.contains("Records not reflected in this answer: 2 conditions, 1 uncertainty."));
        assert!(!html.contains("dissent"));

        let condition_1 = html
            .find(&format!(
                "href=\"#{}\">View condition 1</a>",
                record_anchor("claim", &c1)
            ))
            .expect("first condition must link to its claim");
        let uncertainty_1 = html
            .find(&format!(
                "href=\"#{}\">View uncertainty 1</a>",
                record_anchor("claim", &u1)
            ))
            .expect("uncertainty numbering must start at one");
        let condition_2 = html
            .find(&format!(
                "href=\"#{}\">View condition 2</a>",
                record_anchor("invariant", &i1)
            ))
            .expect("second condition must link to its invariant");
        assert!(condition_1 < uncertainty_1 && uncertainty_1 < condition_2);
        // No identifier is in the notice.
        for id in [c1, u1, i1] {
            assert!(!html.contains(&id.to_string()), "{html}");
        }
    }

    #[test]
    fn partial_perspective_notice_omits_empty_ledger() {
        let html = render_notice(Vec::new());

        assert!(!html.contains("partial-perspective"));
        assert!(!html.contains("Some perspectives are missing."));
    }

    #[test]
    fn withheld_records_are_counted_by_their_own_kind_and_name_no_source() {
        let claim = Uuid::from_u128(6);
        let from = Uuid::from_u128(7);
        let to = Uuid::from_u128(8);
        let html = render_notice(vec![
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::SourceNotSent,
                target: PerspectiveTargetWire::Claim {
                    id: claim.to_string(),
                },
            },
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::SourceNotSent,
                target: PerspectiveTargetWire::Disputes {
                    from: from.to_string(),
                    to: to.to_string(),
                },
            },
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::Uncertainty,
                target: PerspectiveTargetWire::Claim {
                    id: Uuid::from_u128(9).to_string(),
                },
            },
        ]);

        assert!(html.contains(
            "Records not reflected in this answer: 1 uncertainty, 2 records whose sources are not sent to the AI."
        ));
        assert!(html.contains(&format!(
            "href=\"#{}\">View withheld record 1</a>",
            record_anchor("claim", &claim)
        )));
        assert!(html.contains(&format!(
            "href=\"#{}\">View withheld record 2</a>",
            relation_anchor("Disputes", from, to)
        )));
        for id in [claim, from, to] {
            assert!(!html.contains(&id.to_string()), "{html}");
        }
    }

    #[test]
    fn partial_perspective_notice_pluralizes_dissents_and_links_disputes() {
        let from = Uuid::from_u128(4);
        let to = Uuid::from_u128(5);
        let html = render_notice(vec![
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::UnresolvedDissent,
                target: PerspectiveTargetWire::Disputes {
                    from: from.to_string(),
                    to: to.to_string(),
                },
            },
            MissingPerspectiveWire {
                kind: PerspectiveKindWire::UnresolvedDissent,
                target: PerspectiveTargetWire::Disputes {
                    from: to.to_string(),
                    to: from.to_string(),
                },
            },
        ]);

        assert!(html.contains("Records not reflected in this answer: 2 unresolved dissents."));
        let dissent_1 = html
            .find(&format!(
                "href=\"#{}\">View unresolved dissent 1</a>",
                relation_anchor("Disputes", from, to)
            ))
            .expect("first dissent must link to its dispute relation");
        let dissent_2 = html
            .find(&format!(
                "href=\"#{}\">View unresolved dissent 2</a>",
                relation_anchor("Disputes", to, from)
            ))
            .expect("second dissent must retain same-kind numbering");
        assert!(dissent_1 < dissent_2);
        for id in [from, to] {
            assert!(!html.contains(&id.to_string()), "{html}");
        }
    }

    #[component]
    fn AnswerHarness(answer: AiAnswerWire) -> Element {
        rsx! { SharingAnswer { answer, onfollow: move |_: String| {} } }
    }

    fn render_answer(answer: AiAnswerWire) -> String {
        let mut vdom = VirtualDom::new_with_props(AnswerHarness, AnswerHarnessProps { answer });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn answer(stale: Vec<AiStaleReasonWire>) -> AiAnswerWire {
        AiAnswerWire {
            evidence: vec!["Generated evidence".into()],
            hypotheses: vec!["Generated hypothesis".into()],
            unknowns: vec!["Generated unknown".into()],
            inaccessible_evidence_count: 0,
            follow_up: Some(ideapot_wire::AiFollowUpWire {
                question: "Suggested question".into(),
                reason: "Remaining uncertainty".into(),
            }),
            partial_perspective: Default::default(),
            stale,
        }
    }

    #[test]
    fn a_withheld_answer_shows_the_reason_and_no_answer_structure() {
        let html = render_answer(AiAnswerWire::withheld(vec![
            AiStaleReasonWire::SourceDeletionRequested,
        ]));
        for text in [
            "data-component=\"ai-stale\"",
            "Made from an original whose deletion was requested",
            "The text of this output is withheld.",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        for absent in [
            "Evidence",
            "Hypotheses",
            "Unknowns",
            "ai-generated-notice",
            "<details",
            "Ask the question again",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn a_withheld_answer_read_without_the_deletion_reason_draws_no_empty_disclosure() {
        let html = render_answer(AiAnswerWire::withheld(vec![
            AiStaleReasonWire::SourceWithdrawn,
        ]));
        assert!(html.contains("data-component=\"ai-stale\""), "{html}");
        assert!(html.contains("Source withdrawn"), "{html}");
        for absent in [
            "deletion",
            "<details",
            "Historical — evidence changed",
            "Evidence</h4>",
            "ai-generated-notice",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    #[test]
    fn shared_answer_labels_generated_content() {
        for stale in [Vec::new(), vec![AiStaleReasonWire::EvidenceRevised]] {
            let html = render_answer(answer(stale));
            for text in [
                "data-component=\"ai-generated-notice\"",
                "Generated content (not verified)",
                "Evidence",
                "Hypotheses",
                "Unknowns",
                "Follow-up question",
                "Generated evidence",
                "Suggested question",
            ] {
                assert!(html.contains(text), "{text}: {html}");
            }
        }
    }

    #[test]
    fn generated_notice_preserves_partial_notice_adjacency_and_answer_section_order() {
        fn ordered_answer(answer: AiAnswerWire) -> Element {
            rsx! {
                h3 { "Private AI response" }
                SharingAnswer { answer, onfollow: move |_: String| {} }
            }
        }
        let answer = AiAnswerWire {
            evidence: vec!["Recorded input".into()],
            hypotheses: Vec::new(),
            unknowns: Vec::new(),
            inaccessible_evidence_count: 1,
            follow_up: None,
            partial_perspective: PartialPerspectiveWire {
                input_budget: Some(1),
                missing: vec![MissingPerspectiveWire {
                    kind: PerspectiveKindWire::Condition,
                    target: PerspectiveTargetWire::Claim {
                        id: Uuid::from_u128(1).to_string(),
                    },
                }],
            },
            stale: Vec::new(),
        };
        let mut vdom = VirtualDom::new_with_props(ordered_answer, answer);
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        let after_heading = html.split_once("</h3>").unwrap().1;
        assert!(after_heading.starts_with("<div data-component=\"partial-perspective\""));
        let partial = html.find("data-component=\"partial-perspective\"").unwrap();
        let inaccessible = html.find("1 evidence items were omitted").unwrap();
        let generated = html.find("data-component=\"ai-generated-notice\"").unwrap();
        let evidence = html.find("<h4>Evidence</h4>").unwrap();
        assert!(partial < inaccessible && inaccessible < generated && generated < evidence);
    }

    #[test]
    fn the_missing_perspective_notice_comes_first_in_every_answer() {
        let partial = PartialPerspectiveWire {
            input_budget: Some(1),
            missing: vec![MissingPerspectiveWire {
                kind: PerspectiveKindWire::UnresolvedDissent,
                target: PerspectiveTargetWire::Claim {
                    id: Uuid::from_u128(1).to_string(),
                },
            }],
        };
        for stale in [Vec::new(), vec![AiStaleReasonWire::EvidenceRevised]] {
            let mut with_notice = answer(stale.clone());
            with_notice.partial_perspective = partial.clone();
            with_notice.inaccessible_evidence_count = 2;
            let html = render_answer(with_notice);
            let notice = html.find("data-component=\"partial-perspective\"").unwrap();
            let omitted = html.find("2 evidence items were omitted").unwrap();
            let generated = html.find("data-component=\"ai-generated-notice\"").unwrap();
            let evidence = html.find("<h4>Evidence</h4>").unwrap();
            assert!(
                notice < omitted && omitted < generated && generated < evidence,
                "{stale:?}: {html}"
            );
            // Positive control: a reason of history, when there is one, comes
            // before the folded answer and so before the notice.
            if let Some(reason) = html.find("data-component=\"ai-stale\"") {
                assert!(reason < notice, "{html}");
            }
            assert_eq!(
                html.contains("data-component=\"ai-stale\""),
                !stale.is_empty()
            );
        }
    }

    #[test]
    fn stale_answer_is_expandable_history_with_authorized_reasons_only() {
        let answer: AiAnswerWire = serde_json::from_value(serde_json::json!({
            "evidence": ["Historical evidence text"],
            "hypotheses": [],
            "unknowns": [],
            "inaccessible_evidence_count": 0,
            "follow_up": null,
            "stale": ["evidence_revised", "depends_on_stale_answer"]
        }))
        .unwrap();
        let html = render_answer(answer);
        assert!(html.contains("Evidence changed — regenerate before use"));
        assert!(html.contains("Depends on a stale answer"));
        assert!(html.contains("<details"));
        assert!(html.contains("Historical — evidence changed"));
        assert!(html.contains("Historical evidence text"));
        assert!(!html.contains("Source withdrawn"));
        assert!(!html.contains("Original location unavailable"));
    }

    #[test]
    fn a_facilitation_mode_names_only_the_modes_the_server_stores() {
        for (token, name) in [
            ("clarification", Msg::ModeClarification),
            ("conflict_detection", Msg::ModeConflictDetection),
            ("minority_views", Msg::ModeMinorityViews),
            ("insight_generation", Msg::ModeInsightGeneration),
            ("socratic", Msg::ModeSocratic),
        ] {
            assert_eq!(facilitation_mode(token), Some(name), "{token}");
        }
        assert_eq!(facilitation_mode("anything_else"), None);
        assert_eq!(facilitation_mode(""), None);
    }
}
