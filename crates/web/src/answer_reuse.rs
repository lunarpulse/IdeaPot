// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Earlier answers a member can see while typing a question: the list of
//! candidates, the choice of one to read, and the answer read. Nothing here
//! asks the AI; an earlier answer is never presented as the member's own
//! understanding check.

use dioxus::prelude::*;
use ideapot_wire::{AiAnswerWire, ReuseCandidateWire, ReuseContextChangeWire, ReuseSourceWire};

use crate::ai_output::{self, SharingAnswer};
use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::i18n::{use_text, Msg};

/// The first sentence of an answer's text, cut where a list wants it.
fn reuse_summary(answer: &AiAnswerWire) -> String {
    let text = answer
        .evidence
        .iter()
        .chain(&answer.hypotheses)
        .chain(&answer.unknowns)
        .find(|text| !text.trim().is_empty())
        .map_or("", String::as_str);
    let mut chars = text.chars();
    let mut summary: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        summary.push('…');
    }
    summary
}

/// Whose answer a candidate is.
fn source_line(source: ReuseSourceWire) -> Msg {
    match source {
        ReuseSourceWire::Own => Msg::ReuseSourceOwn,
        ReuseSourceWire::Shared => Msg::ReuseSourceShared,
    }
}

#[component]
fn ReuseCandidateList(
    candidates: Vec<ReuseCandidateWire>,
    onuse: EventHandler<(String, String)>,
    onagain: EventHandler<()>,
) -> Element {
    let t = use_text();
    if candidates.is_empty() {
        return rsx! {};
    }
    rsx! {
        section { "aria-labelledby": "reuse-candidates-heading", class: "section stack",
            h3 { id: "reuse-candidates-heading", class: "type-label", "{t.get(Msg::ReuseHeading)}" }
            ul { class: "item-list",
                for (candidate_index, candidate) in candidates.into_iter().enumerate() {
                    li { key: "{candidate.session_id}-{candidate.turn_id}", class: "item stack-tight",
                        p { id: "reuse-author-{candidate_index}", class: "type-label",
                            {t.get(Msg::ReuseAuthor { author: candidate.author.clone() }).into_owned()}
                        }
                        p { class: "type-meta", "{t.get(source_line(candidate.source))}" }
                        if let Some(label) = candidate.facilitation_mode.as_deref().and_then(ai_output::facilitation_mode) {
                            p { class: "type-meta",
                                {t.get(Msg::FacilitationModeLine { label: t.get(label).into_owned() }).into_owned()}
                            }
                        }
                        p { class: "pre-wrap",
                            {t.get(Msg::ReuseQuestion { question: candidate.question.clone() }).into_owned()}
                        }
                        p { {t.get(Msg::ReuseSummary { summary: reuse_summary(&candidate.answer) }).into_owned()} }
                        if candidate.source == ReuseSourceWire::Shared {
                            p { class: "type-meta", "{t.get(Msg::ReuseAnotherMember)}" }
                        }
                        if !candidate.changed_context.is_empty() {
                            p { class: "type-meta",
                                {t.get(Msg::ReuseContextChanged { changes: change_kinds(&candidate.changed_context) }).into_owned()}
                            }
                        }
                        div { class: "action-row",
                            ActionControl {
                                id: "reuse-use-{candidate_index}",
                                label: t.get(Msg::ReuseUse).into_owned(),
                                kind: ActionKind::Secondary,
                                described_by: Some(format!("reuse-author-{candidate_index}")),
                                onclick: move |_| onuse.call((candidate.session_id.clone(), candidate.turn_id.clone())),
                            }
                            ActionControl {
                                id: "reuse-again-{candidate_index}",
                                label: t.get(Msg::ReuseAskAgain).into_owned(),
                                kind: ActionKind::Secondary,
                                described_by: Some(format!("reuse-author-{candidate_index}")),
                                onclick: move |_| onagain.call(()),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// What changed since the answer, as the catalog names it, in the order the
/// server lists it (0 a claim, 1 an invariant, 2 a material).
fn change_kinds(changes: &[ReuseContextChangeWire]) -> Vec<u8> {
    changes
        .iter()
        .map(|change| match change {
            ReuseContextChangeWire::Claim => 0,
            ReuseContextChangeWire::Invariant => 1,
            ReuseContextChangeWire::Material => 2,
        })
        .collect()
}

#[component]
fn ReusedAnswer(candidate: ReuseCandidateWire, onfollow: EventHandler<String>) -> Element {
    let t = use_text();
    rsx! {
        section { "aria-labelledby": "reused-answer-heading", class: "section stack",
            h3 { id: "reused-answer-heading", class: "type-label",
                {t.get(Msg::ReusedAnswerHeading { author: candidate.author.clone() }).into_owned()}
            }
            SharingAnswer { answer: candidate.answer, onfollow }
        }
    }
}

/// Keyed by the complete input context at the callsite. Changing any input
/// unmounts this scope, cancelling both the idle timer and in-flight Use reads.
#[component]
pub(crate) fn ReuseAnswers(
    topic_id: String,
    question: String,
    facilitation_mode: Option<String>,
    onfollow: EventHandler<String>,
) -> Element {
    let t = use_text();
    let mut dismissed = use_signal(|| false);
    let mut selection_generation = use_signal(|| 0_u64);
    let mut selected = use_signal(|| None::<ReuseCandidateWire>);
    let mut notice = use_signal(|| None::<Msg>);
    let lookup_topic_id = topic_id.clone();
    let mut candidates = use_resource(move || {
        let topic_id = lookup_topic_id.clone();
        let question = question.clone();
        let facilitation_mode = facilitation_mode.clone();
        async move {
            #[cfg(feature = "web")]
            {
                if ideapot_wire::normalize_reuse_question(&question)
                    .chars()
                    .count()
                    < 3
                {
                    return Ok(Vec::new());
                }
                gloo_timers::future::TimeoutFuture::new(600).await;
                crate::routes::find_reuse_candidates(topic_id, question, facilitation_mode).await
            }
            #[cfg(not(feature = "web"))]
            {
                let _ = (topic_id, question, facilitation_mode);
                Ok::<_, ServerFnError>(Vec::<ReuseCandidateWire>::new())
            }
        }
    });
    rsx! {
        if !dismissed() {
            if let Some(Ok(found)) = &*candidates.read_unchecked() {
                ReuseCandidateList {
                    candidates: found.clone(),
                    onuse: move |(session_id, turn_id): (String, String)| {
                        // Never render the list's cached answer as the selected answer.
                        dismissed.set(true);
                        selected.set(None);
                        notice.set(None);
                        let generation = selection_generation().wrapping_add(1);
                        selection_generation.set(generation);
                        let topic_id = topic_id.clone();
                        spawn(async move {
                            let result = crate::routes::read_reuse_candidate(topic_id, session_id, turn_id).await;
                            if selection_generation() != generation { return; }
                            match result {
                                Ok(Some(candidate)) => selected.set(Some(candidate)),
                                Ok(None) => notice.set(Some(Msg::ReuseGone)),
                                Err(_) => {
                                    dismissed.set(false);
                                    notice.set(Some(Msg::ReuseLoadFailed));
                                },
                            }
                        });
                    },
                    onagain: move |_| {
                        dismissed.set(true);
                        candidates.cancel();
                        selection_generation.with_mut(|generation| *generation = generation.wrapping_add(1));
                        selected.set(None);
                        notice.set(None);
                    },
                }
            }
        }
        if let Some(candidate) = selected() {
            ReusedAnswer { candidate, onfollow }
        }
        if let Some(text) = notice() {
            FeedbackMessage { id: "reuse-notice", tone: Tone::Info, text: t.get(text).into_owned() }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reuse_candidate(source: ReuseSourceWire) -> ReuseCandidateWire {
        ReuseCandidateWire {
            session_id: "session".into(),
            turn_id: "turn".into(),
            source,
            author: if source == ReuseSourceWire::Own {
                "You"
            } else {
                "junho"
            }
            .into(),
            question: "What matters here?".into(),
            facilitation_mode: Some("clarification".into()),
            answer: AiAnswerWire {
                evidence: vec!["Recorded input".into()],
                hypotheses: Vec::new(),
                unknowns: Vec::new(),
                inaccessible_evidence_count: 0,
                follow_up: None,
                partial_perspective: Default::default(),
                stale: Vec::new(),
            },
            changed_context: vec![
                ReuseContextChangeWire::Claim,
                ReuseContextChangeWire::Material,
            ],
        }
    }

    #[component]
    fn ReuseListHarness(candidates: Vec<ReuseCandidateWire>) -> Element {
        rsx! { ReuseCandidateList { candidates, onuse: move |_| {}, onagain: move |_| {} } }
    }

    fn render_reuse_list(candidates: Vec<ReuseCandidateWire>) -> String {
        let mut vdom =
            VirtualDom::new_with_props(ReuseListHarness, ReuseListHarnessProps { candidates });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn reuse_candidates_preserve_turn_locators_and_show_attribution_and_reasons() {
        let html = render_reuse_list(vec![reuse_candidate(ReuseSourceWire::Shared)]);
        for text in [
            "aria-labelledby=\"reuse-candidates-heading\"",
            "Earlier answers you can see",
            "<ul",
            "<li",
            "Author: junho",
            "Source: Shared answer",
            "Facilitation mode: Clarification",
            "Question: What matters here?",
            "Summary: Recorded input",
            "your own question is asked from your perspective",
            "Context changed since this answer: claim, material",
            "Use this answer",
            "Ask again",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(!html.contains("<article"), "{html}");
        assert!(!html.contains(">What matters here?</p>"), "{html}");
        assert!(!html.contains(">Recorded input</p>"), "{html}");
        assert!(!html.contains("type=\"submit\""), "{html}");
        let own = render_reuse_list(vec![reuse_candidate(ReuseSourceWire::Own)]);
        assert!(own.contains("Author: You"), "{own}");
        assert!(!own.contains("Another member"), "{own}");
        let empty = render_reuse_list(Vec::new());
        assert!(!empty.contains("<section"), "{empty}");
        assert!(!empty.contains("Earlier answers"), "{empty}");
    }

    #[test]
    fn reuse_actions_keep_exact_names_and_describe_their_own_author() {
        let first = reuse_candidate(ReuseSourceWire::Shared);
        let mut second = reuse_candidate(ReuseSourceWire::Own);
        second.turn_id = "other-turn".into();
        let html = render_reuse_list(vec![first, second]);
        for id in ["reuse-author-0", "reuse-author-1"] {
            assert_eq!(html.matches(&format!("id=\"{id}\"")).count(), 1, "{html}");
            assert_eq!(
                html.matches(&format!("aria-describedby=\"{id}\"")).count(),
                2,
                "{html}"
            );
        }
        assert_eq!(
            html.matches(">Use this answer</button>").count(),
            2,
            "{html}"
        );
        assert_eq!(html.matches(">Ask again</button>").count(), 2, "{html}");
    }

    #[component]
    fn ReusedHarness(candidate: ReuseCandidateWire) -> Element {
        rsx! { ReusedAnswer { candidate, onfollow: move |_| {} } }
    }

    #[test]
    fn reused_answer_is_not_an_understanding_check_and_uses_existing_generated_renderer() {
        let mut vdom = VirtualDom::new_with_props(
            ReusedHarness,
            ReusedHarnessProps {
                candidate: reuse_candidate(ReuseSourceWire::Shared),
            },
        );
        vdom.rebuild_in_place();
        let html = dioxus_ssr::render(&vdom);
        assert!(
            html.contains("Earlier answer by junho · not your understanding check"),
            "{html}"
        );
        let notice = html.find("data-component=\"ai-generated-notice\"").unwrap();
        let evidence = html.find("<h4>Evidence</h4>").unwrap();
        assert!(notice < evidence, "{html}");
        assert!(html.contains("Recorded input"), "{html}");
        assert!(!html.contains("<article"), "{html}");
        assert!(!html.contains("checkbox"), "{html}");
    }
}
