// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Earlier answers a member can see while typing a question: the list of
//! candidates, the choice of one to read, and the answer read. Nothing here
//! asks the AI; an earlier answer is never presented as the member's own
//! understanding check.

use dioxus::prelude::*;
use ideapot_wire::{
    normalize_reuse_question, AiAnswerWire, ExpertAnswerCandidateWire, ExpertAnswerSourceWire,
    ReuseCandidateWire, ReuseContextChangeWire, ReuseSourceWire,
};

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

/// The first 120 characters of an expert's answer, cut where a list wants it.
fn expert_answer_summary(answer: &str) -> String {
    let mut chars = answer.chars();
    let mut summary: String = chars.by_ref().take(120).collect();
    if chars.next().is_some() {
        summary.push('…');
    }
    summary
}

/// The heading of the earlier expert answers, a nested section inside the
/// request composer and a section of its own beside the question.
#[component]
fn ReuseHeadingLevel(id: String, nested: bool, text: String) -> Element {
    rsx! {
        if nested {
            h4 { id: "{id}", class: "type-label", "{text}" }
        } else {
            h3 { id: "{id}", class: "type-label", "{text}" }
        }
    }
}

#[component]
fn ExpertAnswerCandidateList(
    id_prefix: String,
    heading: String,
    candidates: Vec<ExpertAnswerCandidateWire>,
    onuse: EventHandler<String>,
    onagain: EventHandler<()>,
) -> Element {
    let t = use_text();
    if candidates.is_empty() {
        return rsx! {};
    }
    let nested = id_prefix == "composer";
    rsx! {
        section { "aria-labelledby": "{id_prefix}-expert-reuse-heading", class: "section stack",
            ReuseHeadingLevel { id: "{id_prefix}-expert-reuse-heading", nested, text: heading }
            ul { class: "item-list",
                for (index, candidate) in candidates.into_iter().enumerate() {
                    li { key: "{candidate.request_id}", class: "item stack-tight",
                        p { id: "{id_prefix}-expert-reuse-author-{index}", class: "type-label",
                            {t.get(Msg::ExpertReuseAnsweredBy { author: candidate.author.clone() }).into_owned()}
                        }
                        p { class: "type-meta",
                            {t.get(Msg::ExpertReuseAskedBy { requester: candidate.requester.clone() }).into_owned()}
                        }
                        p { class: "type-meta",
                            match candidate.source {
                                ExpertAnswerSourceWire::AnswerToYou => rsx! { "{t.get(Msg::ExpertSourceToYou)}" },
                                ExpertAnswerSourceWire::YourAnswer => rsx! {
                                    {t.get(Msg::ExpertSourceYours { requester: candidate.requester.clone() }).into_owned()}
                                },
                            }
                        }
                        p { class: "pre-wrap",
                            {t.get(Msg::ExpertQuestionLine { text: candidate.question.clone() }).into_owned()}
                        }
                        p {
                            {t.get(Msg::ExpertAnswerLine { text: expert_answer_summary(&candidate.answer) }).into_owned()}
                        }
                        p { class: "type-meta",
                            {t.get(Msg::ExpertReuseAtVersion { version: candidate.context_topic_version }).into_owned()}
                        }
                        if candidate.source == ExpertAnswerSourceWire::AnswerToYou {
                            p { class: "type-meta", "{t.get(Msg::ExpertNotUnderstanding)}" }
                        }
                        if !candidate.changed_context.is_empty() {
                            p { class: "type-meta",
                                {t.get(Msg::ReuseContextChanged { changes: change_kinds(&candidate.changed_context) }).into_owned()}
                            }
                        }
                        div { class: "action-row",
                            ActionControl {
                                id: "{id_prefix}-expert-reuse-use-{index}",
                                label: t.get(Msg::ReuseUse).into_owned(),
                                kind: ActionKind::Secondary,
                                described_by: Some(format!("{id_prefix}-expert-reuse-author-{index}")),
                                onclick: {
                                    let request_id = candidate.request_id.clone();
                                    move |_| onuse.call(request_id.clone())
                                },
                            }
                            ActionControl {
                                id: "{id_prefix}-expert-reuse-again-{index}",
                                label: t.get(Msg::ReuseAskAgain).into_owned(),
                                kind: ActionKind::Secondary,
                                described_by: Some(format!("{id_prefix}-expert-reuse-author-{index}")),
                                onclick: move |_| onagain.call(()),
                            }
                        }
                    }
                }
            }
        }
    }
}

/// The full text of a chosen earlier expert answer: human text attributed to
/// its author, never a generated answer and never an understanding check.
#[component]
fn ReusedExpertAnswer(id_prefix: String, candidate: ExpertAnswerCandidateWire) -> Element {
    let t = use_text();
    let heading = match candidate.source {
        ExpertAnswerSourceWire::AnswerToYou => t
            .get(Msg::ExpertAnswerLabel {
                expert: candidate.author.clone(),
            })
            .into_owned(),
        ExpertAnswerSourceWire::YourAnswer => t.get(Msg::YourEarlierExpertAnswer).into_owned(),
    };
    let nested = id_prefix == "composer";
    rsx! {
        section { "aria-labelledby": "{id_prefix}-reused-expert-answer-heading", class: "section stack",
            ReuseHeadingLevel { id: "{id_prefix}-reused-expert-answer-heading", nested, text: heading }
            p { class: "pre-wrap",
                {t.get(Msg::ExpertQuestionLine { text: candidate.question.clone() }).into_owned()}
            }
            p { class: "pre-wrap",
                {t.get(Msg::ExpertAnswerLine { text: candidate.answer.clone() }).into_owned()}
            }
        }
    }
}

/// How long a lookup may take before it counts as failed.
#[cfg(feature = "web")]
const LOOKUP_TIMEOUT_MS: u32 = 15_000;

/// How the lookup for one question text ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum LookupOutcome {
    Empty,
    Found,
    Failed,
}

/// Earlier expert answers for the question being written. The question box
/// passes no recipient (viewer = the asker); the request composer passes the
/// chosen recipient (viewers = the asker and that recipient). Keyed by the
/// complete input at the callsite: changing it unmounts this scope, cancelling
/// the idle timer and in-flight reads. Never submits or fills anything.
#[component]
pub(crate) fn ExpertAnswerReuse(
    id_prefix: String,
    topic_id: String,
    question: String,
    recipient_id: Option<String>,
    #[props(default)] recipient_handle: Option<String>,
    #[props(default)] onstarted: EventHandler<()>,
    #[props(default)] onsettled: EventHandler<LookupOutcome>,
) -> Element {
    let t = use_text();
    let mut dismissed = use_signal(|| false);
    let mut selection_generation = use_signal(|| 0_u64);
    let mut selected = use_signal(|| None::<ExpertAnswerCandidateWire>);
    let mut notice = use_signal(|| None::<Msg>);
    let lookup_topic_id = topic_id.clone();
    let lookup_recipient = recipient_id.clone();
    let mut candidates = use_resource(move || {
        let topic_id = lookup_topic_id.clone();
        let question = question.clone();
        let recipient_id = lookup_recipient.clone();
        async move {
            if normalize_reuse_question(&question).chars().count() < 3 {
                return Ok(Vec::new());
            }
            #[cfg(feature = "web")]
            {
                gloo_timers::future::TimeoutFuture::new(600).await;
                crate::expert_request::find_expert_answer_candidates(
                    topic_id,
                    question,
                    recipient_id,
                )
                .await
            }
            #[cfg(not(feature = "web"))]
            {
                let _ = (topic_id, recipient_id);
                Ok::<_, ServerFnError>(Vec::<ExpertAnswerCandidateWire>::new())
            }
        }
    });
    // A lookup that never returns ends as a failure, so the person can go on.
    let mut timed_out = use_signal(|| false);
    use_hook(move || {
        spawn(async move {
            #[cfg(feature = "web")]
            {
                gloo_timers::future::TimeoutFuture::new(LOOKUP_TIMEOUT_MS).await;
                timed_out.set(true);
            }
            #[cfg(not(feature = "web"))]
            {
                let _ = &mut timed_out;
            }
        });
    });
    // The composer holds its preview until this lookup has ended, either way.
    use_effect(move || onstarted.call(()));
    use_effect(move || {
        let outcome = match &*candidates.read() {
            None if timed_out() && !*dismissed.peek() => LookupOutcome::Failed,
            None => return,
            Some(Ok(found)) if found.is_empty() => LookupOutcome::Empty,
            Some(Ok(_)) => LookupOutcome::Found,
            Some(Err(_)) => LookupOutcome::Failed,
        };
        onsettled.call(outcome);
    });
    let lookup_failed = match &*candidates.read_unchecked() {
        Some(Err(_)) => true,
        None => timed_out() && !dismissed(),
        Some(Ok(_)) => false,
    };
    let heading = match &recipient_handle {
        Some(handle) => t
            .get(Msg::ExpertReuseWith {
                handle: handle.clone(),
            })
            .into_owned(),
        None => t.get(Msg::ExpertReuseAlone).into_owned(),
    };
    rsx! {
        if !dismissed() {
            if let Some(Ok(found)) = &*candidates.read_unchecked() {
                ExpertAnswerCandidateList {
                    id_prefix: id_prefix.clone(),
                    heading,
                    candidates: found.clone(),
                    onuse: move |request_id: String| {
                        // Never render the list's cached answer as the selected answer.
                        dismissed.set(true);
                        selected.set(None);
                        notice.set(None);
                        let generation = selection_generation().wrapping_add(1);
                        selection_generation.set(generation);
                        let topic_id = topic_id.clone();
                        let recipient_id = recipient_id.clone();
                        spawn(async move {
                            let result = crate::expert_request::read_expert_answer_candidate(topic_id, request_id, recipient_id).await;
                            if selection_generation() != generation { return; }
                            match result {
                                Ok(Some(candidate)) => selected.set(Some(candidate)),
                                Ok(None) => notice.set(Some(Msg::ReuseGone)),
                                Err(_) => {
                                    dismissed.set(false);
                                    notice.set(Some(Msg::ReuseLoadFailed));
                                }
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
        if lookup_failed {
            FeedbackMessage {
                id: "{id_prefix}-expert-reuse-lookup-failed",
                tone: Tone::Error,
                text: t.get(Msg::ReuseLoadFailed).into_owned(),
            }
        }
        if let Some(candidate) = selected() {
            ReusedExpertAnswer { id_prefix: id_prefix.clone(), candidate }
        }
        if let Some(text) = notice() {
            FeedbackMessage { id: "{id_prefix}-expert-reuse-notice", tone: Tone::Info, text: t.get(text).into_owned() }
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

    fn render<P: Clone + 'static>(root: fn(P) -> Element, props: P) -> String {
        let mut vdom = VirtualDom::new_with_props(root, props);
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    fn assert_quiet(html: &str) {
        for absent in [
            "<article",
            "<details",
            "role=\"status\"",
            "role=\"alert\"",
            "ai-generated-notice",
        ] {
            assert!(!html.contains(absent), "{absent}: {html}");
        }
    }

    fn candidate(
        id: &str,
        source: ExpertAnswerSourceWire,
        answer: &str,
    ) -> ExpertAnswerCandidateWire {
        ExpertAnswerCandidateWire {
            request_id: id.into(),
            source,
            author: match source {
                ExpertAnswerSourceWire::AnswerToYou => "jimin".into(),
                ExpertAnswerSourceWire::YourAnswer => "You".into(),
            },
            requester: match source {
                ExpertAnswerSourceWire::AnswerToYou => "You".into(),
                ExpertAnswerSourceWire::YourAnswer => "junho".into(),
            },
            question: "Which cohort?".into(),
            answer: answer.into(),
            context_topic_version: 7,
            changed_context: vec![
                ReuseContextChangeWire::Claim,
                ReuseContextChangeWire::Material,
            ],
        }
    }

    #[component]
    fn CandidateHarness(
        id_prefix: String,
        heading: String,
        candidates: Vec<ExpertAnswerCandidateWire>,
    ) -> Element {
        rsx! {
            ExpertAnswerCandidateList {
                id_prefix,
                heading,
                candidates,
                onuse: move |_: String| {},
                onagain: move |_: ()| {},
            }
        }
    }

    fn render_candidates(
        id_prefix: &str,
        heading: &str,
        candidates: Vec<ExpertAnswerCandidateWire>,
    ) -> String {
        render(
            CandidateHarness,
            CandidateHarnessProps {
                id_prefix: id_prefix.into(),
                heading: heading.into(),
                candidates,
            },
        )
    }

    #[test]
    fn expert_answer_candidates_carry_attribution_source_and_reasons() {
        let long = "x".repeat(130);
        let html = render_candidates(
            "private",
            "Earlier expert answers you can see",
            vec![
                candidate("r1", ExpertAnswerSourceWire::AnswerToYou, &long),
                candidate("r2", ExpertAnswerSourceWire::YourAnswer, "Short answer"),
            ],
        );
        for text in [
            "aria-labelledby=\"private-expert-reuse-heading\"",
            "<h3 id=\"private-expert-reuse-heading\"",
            "Earlier expert answers you can see",
            "<ul",
            "Answered by: jimin",
            "Asked by: You",
            "Source: An expert answer to your request",
            "Answered by: You",
            "Asked by: junho",
            "Source: Your answer to junho&#39;s request",
            "Question: Which cohort?",
            "Answer: Short answer",
            "Answered at topic version 7",
            "Context changed since this answer: claim, material",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(
            html.contains(&format!("Answer: {}…", "x".repeat(120))),
            "{html}"
        );
        assert!(!html.contains(&"x".repeat(121)), "{html}");
        assert_eq!(
            html.matches(
                "An expert&#39;s answer is their own contribution — it is not your understanding check"
            )
            .count(),
            1,
            "only another member's answer carries the contribution line: {html}"
        );
        for id in [
            "private-expert-reuse-author-0",
            "private-expert-reuse-author-1",
        ] {
            assert_eq!(html.matches(&format!("id=\"{id}\"")).count(), 1, "{html}");
            assert_eq!(
                html.matches(&format!("aria-describedby=\"{id}\"")).count(),
                2,
                "{html}"
            );
        }
        assert_eq!(html.matches(">Use this answer</button>").count(), 2);
        assert_eq!(html.matches(">Ask again</button>").count(), 2);
        assert!(!html.contains("type=\"submit\""), "{html}");
        assert_quiet(&html);
    }

    #[test]
    fn the_composer_list_is_a_nested_section_naming_the_recipient_and_absent_when_empty() {
        let html = render_candidates(
            "composer",
            "Earlier expert answers you and jimin can see",
            vec![candidate("r1", ExpertAnswerSourceWire::AnswerToYou, "A-1")],
        );
        assert!(
            html.contains("<h4 id=\"composer-expert-reuse-heading\""),
            "{html}"
        );
        assert!(
            html.contains("Earlier expert answers you and jimin can see"),
            "{html}"
        );
        assert!(
            html.contains("id=\"composer-expert-reuse-author-0\""),
            "{html}"
        );
        let empty = render_candidates("composer", "Earlier expert answers", Vec::new());
        assert!(!empty.contains("<section"), "{empty}");
        assert!(!empty.contains("Earlier expert answers"), "{empty}");
    }

    #[component]
    fn ReusedExpertHarness(id_prefix: String, candidate: ExpertAnswerCandidateWire) -> Element {
        rsx! { ReusedExpertAnswer { id_prefix, candidate } }
    }

    #[test]
    fn a_used_expert_answer_is_full_human_text_and_not_an_understanding_check() {
        let long = "y".repeat(130);
        let html = render(
            ReusedExpertHarness,
            ReusedExpertHarnessProps {
                id_prefix: "private".into(),
                candidate: candidate("r1", ExpertAnswerSourceWire::AnswerToYou, &long),
            },
        );
        for text in [
            "aria-labelledby=\"private-reused-expert-answer-heading\"",
            "<h3 id=\"private-reused-expert-answer-heading\"",
            "Expert answer by jimin · not your understanding check",
            "Question: Which cohort?",
        ] {
            assert!(html.contains(text), "{text}: {html}");
        }
        assert!(html.contains(&format!("Answer: {long}")), "{html}");
        assert_quiet(&html);
        let own = render(
            ReusedExpertHarness,
            ReusedExpertHarnessProps {
                id_prefix: "composer".into(),
                candidate: candidate("r1", ExpertAnswerSourceWire::YourAnswer, "A-1"),
            },
        );
        assert!(
            own.contains("<h4 id=\"composer-reused-expert-answer-heading\""),
            "{own}"
        );
        assert!(
            own.contains("Your earlier expert answer · not an understanding check"),
            "{own}"
        );
    }
}
