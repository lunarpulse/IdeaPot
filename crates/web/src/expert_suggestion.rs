// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The request composer's explicit "Suggest an order with AI": the author asks
//! after writing the question, the model orders only the listed candidates,
//! and nothing is selected for the author. The ask is never automatic and its
//! outcome is held here only (never stored); a refusal or failure says so and
//! leaves the deterministic candidate list as it was.
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::{ExpertSuggestionRequestWire, ExpertSuggestionWire};

use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::i18n::{use_text, Msg};

/// What the ask left: nothing, a request on its way, the order for one
/// question text, or the sentence of why there is none.
#[derive(Debug, Clone, PartialEq)]
enum Asked {
    Idle,
    Busy,
    Shown {
        question: String,
        order: ExpertSuggestionWire,
    },
    Failed(Msg),
}

/// The sentence of a refused or failed ask, from the refusal the server sent.
pub(crate) fn failure_text(refusal: crate::refusal::Rejection) -> Msg {
    use ideapot_wire::MessageCodeWire as C;
    match refusal.code() {
        Some(C::Denied) => Msg::ExpertSuggestNotApproved,
        Some(C::BudgetExhausted) => Msg::ExpertSuggestLimit,
        Some(C::AiUnavailable) => Msg::ExpertSuggestUnavailable,
        _ => refusal
            .model_call_failure()
            .unwrap_or(Msg::ExpertSuggestUnavailable),
    }
}

/// The ask and its result, drawn inside the request form after the question.
/// `question` is the text as written now; an order made for other text is not
/// shown.
#[component]
pub(crate) fn ExpertSuggestion(session_id: String, question: String) -> Element {
    let t = use_text();
    let mut asked = use_signal(|| Asked::Idle);
    // One command per question text, kept while the text is unchanged so a
    // retry after a lost response replays the ask instead of making a new one.
    let mut command = use_signal(|| (String::new(), Uuid::now_v7()));
    let written = question.trim().to_owned();
    let busy = matches!(asked(), Asked::Busy);
    let ask_session = session_id.clone();
    let ask_question = written.clone();
    let shown = match asked() {
        Asked::Shown { question, order } if question == written => Some(order),
        _ => None,
    };
    let failed = match asked() {
        Asked::Failed(msg) => Some(msg),
        _ => None,
    };
    rsx! {
        div { class: "stack-tight", "data-component": "expert-suggestion",
            ActionControl {
                id: "expert-request-suggest",
                label: t.get(Msg::ExpertSuggestAsk).into_owned(),
                kind: ActionKind::Secondary,
                busy,
                busy_label: t.get(Msg::ExpertSuggestBusy).into_owned(),
                described_by: Some("expert-request-suggest-help".to_owned()),
                onclick: move |_| {
                    if ask_question.is_empty() {
                        asked.set(Asked::Failed(Msg::ExpertSuggestNeedQuestion));
                        return;
                    }
                    let id = {
                        let mut held = command.write();
                        if held.0 != ask_question {
                            *held = (ask_question.clone(), Uuid::now_v7());
                        }
                        held.1
                    };
                    let request = ExpertSuggestionRequestWire {
                        session_id: ask_session.clone(),
                        command_id: id.to_string(),
                        question: ask_question.clone(),
                    };
                    let question = ask_question.clone();
                    asked.set(Asked::Busy);
                    spawn(async move {
                        let outcome = match crate::expert_request::suggest_expert_recipients(request).await {
                            Ok(order) => Asked::Shown { question, order },
                            Err(error @ ServerFnError::ServerError { .. }) => {
                                Asked::Failed(failure_text(crate::refusal::rejection_of(&error)))
                            }
                            Err(_) => Asked::Failed(Msg::ExpertSuggestUnavailable),
                        };
                        asked.set(outcome);
                    });
                },
            }
            p { id: "expert-request-suggest-help", class: "type-meta",
                "{t.get(Msg::ExpertSuggestHelp)}"
            }
            if let Some(msg) = failed {
                FeedbackMessage {
                    id: "expert-request-suggest-status",
                    tone: Tone::Error,
                    text: format!("{} {}", t.get(msg), t.get(Msg::ExpertSuggestFallback)),
                }
            }
            if let Some(order) = shown {
                section {
                    id: "expert-request-suggestion",
                    "aria-labelledby": "expert-request-suggestion-heading",
                    "data-component": "expert-request-suggestion",
                    h4 { id: "expert-request-suggestion-heading", "{t.get(Msg::ExpertSuggestHeading)}" }
                    ol {
                        for (index, expert) in order.suggestions.iter().enumerate() {
                            li { key: "{expert.member_id}",
                                {t.get(Msg::ExpertSuggestPosition {
                                    position: index + 1,
                                    handle: expert.handle.clone(),
                                    reason: expert.reason.clone(),
                                }).into_owned()}
                            }
                        }
                    }
                    p { class: "type-meta",
                        {t.get(Msg::ExpertSuggestChoose { remaining: order.remaining }).into_owned()}
                    }
                }
            }
        }
    }
}
