//! The workspace home: the signed-in person's topic list, the attention list
//! and an on-demand form that opens a topic. Text comes from the catalog; the
//! controls are the shared ones.

use dioxus::prelude::*;
use ideapot_kernel::Uuid;

use crate::controls::{ActionControl, ActionKind, FeedbackMessage, InputControl, Tone};
use crate::i18n::{use_text, Msg};
use crate::refusal::{rejection_of, Rejection};
use crate::routes::{open_topic, Route};

#[cfg(feature = "web")]
use crate::routes::list_topics_reflected;
#[cfg(any(feature = "web", test))]
use std::future::Future;

/// Route component for `Home {}` — renders the topic-list home page (the app
/// entry surface). The `Routable` macro resolves the `Home` variant to this
/// component by name.
#[component]
pub fn Home() -> Element {
    rsx! { TopicHome {} }
}

/// How the last open-topic attempt ended, for the form's feedback line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum OpenOutcome {
    /// The server answered with a refusal (worded from its code).
    Rejected(Rejection),
    /// No answer arrived: the request is retained and sent again unchanged.
    Unknown,
}

/// What the focus moves to after the form opens or closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum FocusTarget {
    TitleField,
    Toggle,
}

/// The topic list in its loading, failed, empty and loaded states.
#[component]
pub(crate) fn TopicsList(
    topics: Option<Result<Vec<ideapot_wire::TopicListItemWire>, String>>,
) -> Element {
    let t = use_text();
    match topics {
        Some(Ok(items)) if items.is_empty() => rsx! {
            p { "{t.get(Msg::TopicsEmpty)}" }
        },
        Some(Ok(items)) => rsx! {
            // <12.29> One gloss for the `Topic vN` of every row below.
            p { class: "type-meta", "data-gloss": "topic", "{t.get(Msg::TopicVersionGloss)}" }
            ul {
                class: "item-list",
                "data-cursor": "{items.last().map(|item| item.cursor.as_str()).unwrap_or(\"\")}",
                for item in items.iter() {
                    li {
                        key: "{item.topic_id}",
                        "data-topic-id": "{item.topic_id}",
                        class: "item",
                        h3 { class: "type-label",
                            Link {
                                to: Route::Topic { id: item.topic_id.to_string() },
                                class: "topic-link",
                                "{item.title}"
                            }
                        }
                        p { class: "type-meta", "{t.get(Msg::TopicVersion(item.version))}" }
                    }
                }
            }
        },
        Some(Err(_)) => rsx! {
            FeedbackMessage {
                id: "topics-load-failed",
                tone: Tone::Error,
                text: t.get(Msg::TopicsLoadFailed).into_owned(),
            }
        },
        None => rsx! {
            FeedbackMessage {
                id: "topics-loading",
                tone: Tone::Info,
                text: t.get(Msg::TopicsLoading).into_owned(),
            }
        },
    }
}

/// The feedback line of the last open-topic attempt.
#[component]
pub(crate) fn OpenOutcomeMessage(outcome: Option<OpenOutcome>) -> Element {
    let t = use_text();
    match outcome {
        Some(OpenOutcome::Rejected(reason)) => rsx! {
            FeedbackMessage {
                id: "open-topic-outcome",
                tone: Tone::Error,
                text: t.get(Msg::OpenTopicRejected(reason)).into_owned(),
            }
        },
        Some(OpenOutcome::Unknown) => rsx! {
            FeedbackMessage {
                id: "open-topic-outcome",
                tone: Tone::Error,
                text: t.get(Msg::OpenTopicUnknown).into_owned(),
            }
        },
        None => rsx! {},
    }
}

/// What the simple view would hide of the home's open-topic form: a request
/// on its way or without a known result is one unconfirmed request; otherwise
/// a title or purpose typed is one unsent form.
fn held_by_home(unconfirmed: bool, typed: bool) -> crate::work_mode::Held {
    crate::work_mode::Held {
        unsent: u32::from(!unconfirmed && typed),
        unconfirmed: u32::from(unconfirmed),
    }
}

/// The topic list as read: none before the first answer, the list, or the
/// failure's text.
type TopicsRead = Option<Result<Vec<ideapot_wire::TopicListItemWire>, String>>;

/// The home's topic list, read live: again with every live change of a topic
/// (and every reset) and with `revision` (a topic opened here). One request
/// is on the wire at a time and the reasons that come meanwhile make one
/// request after it ([`crate::live_updates::ReadFlight`]); a newer reason
/// replaces the read waiting for its turn, and a request it supersedes is
/// not applied. A list and its cursor are visible only in the access epoch
/// in which they were read. `fetch` is the reflected read.
#[cfg(any(feature = "web", test))]
fn use_topic_list_from<F, Fut>(revision: Signal<u64>, fetch: F) -> (TopicsRead, String)
where
    F: Fn(Option<String>) -> Fut + Copy + 'static,
    Fut: Future<
            Output = Result<
                ideapot_wire::ReflectedReadWire<Vec<ideapot_wire::TopicListItemWire>>,
                ServerFnError,
            >,
        > + 'static,
{
    let mut live = use_context::<crate::live_updates::LiveState>();
    let mut snapshot = use_signal(|| (0_u64, TopicsRead::None, String::new()));
    let minimum = crate::live_updates::use_minimum(None, &[ideapot_wire::ChangeKind::Topic]);
    let flight = crate::live_updates::use_read_flight();
    let running =
        use_hook(|| std::rc::Rc::new(std::cell::Cell::new(None::<dioxus::dioxus_core::Task>)));
    use_effect(move || {
        let _ = revision();
        let minimum = minimum();
        let reset = minimum.reset;
        let minimum = minimum.cursor;
        if let Some(superseded) = running.take() {
            superseded.cancel();
        }
        let flight = flight.clone();
        running.set(Some(spawn(async move {
            let asked = minimum.clone();
            let result = flight.read(0, move || fetch(asked.clone())).await;
            if *live.epoch.peek() != reset {
                return;
            }
            match result {
                Ok((items, reflected)) => {
                    if minimum.is_some() {
                        live.applied.set(Some(reflected.clone()));
                    }
                    snapshot.set((reset, Some(Ok(items)), reflected));
                }
                Err(error) => {
                    let mut snapshot = snapshot.write();
                    if snapshot.0 != reset {
                        snapshot.0 = reset;
                        snapshot.2.clear();
                    }
                    snapshot.1 = Some(Err(error.to_string()));
                }
            }
        })));
    });
    let snapshot = snapshot.read();
    if snapshot.0 == (live.epoch)() {
        (snapshot.1.clone(), snapshot.2.clone())
    } else {
        (None, String::new())
    }
}

#[component]
fn TopicHome() -> Element {
    let t = use_text();
    let mut title = use_signal(String::new);
    let mut purpose = use_signal(String::new);
    let mut outcome = use_signal(|| None::<OpenOutcome>);
    let mut submitting = use_signal(|| false);
    let mut pending_request = use_signal(|| None::<ideapot_wire::OpenTopicRequestWire>);
    let mut form_open = use_signal(|| false);
    let mut focus_target = use_signal(|| None::<FocusTarget>);
    crate::work_mode::use_held_input(move || {
        held_by_home(
            submitting() || outcome() == Some(OpenOutcome::Unknown),
            !title.read().is_empty() || !purpose.read().is_empty(),
        )
    });
    let mut title_field = use_signal(|| None::<std::rc::Rc<MountedData>>);
    let mut toggle = use_signal(|| None::<std::rc::Rc<MountedData>>);
    #[cfg(feature = "web")]
    let mut list_revision = use_signal(|| 0_u64);
    #[cfg(feature = "web")]
    let mut hydrated = use_signal(|| false);
    #[cfg(not(feature = "web"))]
    let hydrated = use_signal(|| false);
    #[cfg(feature = "web")]
    let (topics, reflected_cursor) = use_topic_list_from(list_revision, list_topics_reflected);
    #[cfg(not(feature = "web"))]
    let (topics, reflected_cursor) = (TopicsRead::None, String::new());
    // Focus moves after the render that shows or hides the form: a hidden
    // field cannot take focus.
    use_effect(move || {
        let Some(target) = focus_target() else {
            return;
        };
        focus_target.set(None);
        let field = match target {
            FocusTarget::TitleField => title_field.peek().clone(),
            FocusTarget::Toggle => toggle.peek().clone(),
        };
        if let Some(field) = field {
            spawn(async move {
                let _ = field.set_focus(true).await;
            });
        }
    });
    rsx! {
        main {
            "data-hydrated": if hydrated() { "true" } else { "false" },
            "data-reflected-cursor": "{reflected_cursor}",
            onmounted: move |_| {
                #[cfg(feature = "web")]
                {
                    hydrated.set(true);
                }
            },
            class: "screen",
            div { class: "screen-column",
                h1 { class: "type-heading", tabindex: "-1", "{t.get(Msg::HomeHeading)}" }
                crate::attention::AttentionList {}
                section { class: "section stack", "aria-labelledby": "your-topics-heading",
                    h2 { id: "your-topics-heading", class: "type-heading",
                        "{t.get(Msg::YourTopicsHeading)}"
                    }
                    TopicsList { topics }
                }
                div { class: "action-row",
                    ActionControl {
                        id: "open-topic-toggle",
                        label: t.get(Msg::OpenTopicAction).into_owned(),
                        kind: ActionKind::Primary,
                        expanded: form_open(),
                        controls: "open-topic-form".to_string(),
                        described_by: "open-topic-description".to_string(),
                        onmounted: move |event: MountedEvent| toggle.set(Some(event.data())),
                        onclick: move |_| {
                            let open = !form_open();
                            form_open.set(open);
                            focus_target.set(Some(if open {
                                FocusTarget::TitleField
                            } else {
                                FocusTarget::Toggle
                            }));
                        },
                    }
                    crate::work_mode::WriteRegion {
                        p { id: "open-topic-description", class: "type-meta",
                            "{t.get(Msg::OpenTopicDescription)}"
                        }
                    }
                }
                crate::work_mode::WriteRegion {
                    div { id: "open-topic-form", class: "section stack", hidden: !form_open(),
                        InputControl {
                            id: "topic-title",
                            label: t.get(Msg::TopicTitleLabel).into_owned(),
                            value: title(),
                            disabled: submitting(),
                            oninput: move |event: FormEvent| title.set(event.value()),
                            onmounted: move |event: MountedEvent| title_field.set(Some(event.data())),
                        }
                        InputControl {
                            id: "topic-purpose",
                            label: t.get(Msg::TopicPurposeLabel).into_owned(),
                            multiline: true,
                            value: purpose(),
                            disabled: submitting(),
                            oninput: move |event: FormEvent| purpose.set(event.value()),
                        }
                        div { class: "action-row",
                            ActionControl {
                                id: "open-topic-submit",
                                label: t.get(Msg::OpenTopicSubmit).into_owned(),
                                kind: ActionKind::Primary,
                                busy: submitting(),
                                busy_label: t.get(Msg::OpenTopicWorking).into_owned(),
                                onclick: move |_| {
                                    let title_value = title();
                                    let purpose_value = purpose();
                                    let retry = pending_request
                                        .read()
                                        .as_ref()
                                        .filter(|request| {
                                            request.title == title_value
                                                && request.purpose == purpose_value
                                        })
                                        .cloned();
                                    let request = match retry {
                                        Some(request) => request,
                                        None => {
                                            let request = ideapot_wire::OpenTopicRequestWire {
                                                schema_version: ideapot_wire::WIRE_SCHEMA_VERSION,
                                                command_id: Uuid::now_v7(),
                                                title: title_value,
                                                purpose: purpose_value,
                                            };
                                            pending_request.set(Some(request.clone()));
                                            request
                                        }
                                    };
                                    submitting.set(true);
                                    outcome.set(None);
                                    spawn(async move {
                                        match open_topic(request).await {
                                            Ok(_) => {
                                                pending_request.set(None);
                                                title.set(String::new());
                                                purpose.set(String::new());
                                                // The list reads again, in its turn.
                                                #[cfg(feature = "web")]
                                                {
                                                    list_revision += 1;
                                                }
                                            }
                                            // The server answered: word its refusal. Anything
                                            // else is an unknown outcome; the retained request
                                            // goes out again unchanged.
                                            Err(error @ ServerFnError::ServerError { .. }) => {
                                                outcome.set(Some(OpenOutcome::Rejected(
                                                    rejection_of(&error),
                                                )));
                                            }
                                            Err(_) => outcome.set(Some(OpenOutcome::Unknown)),
                                        }
                                        submitting.set(false);
                                    });
                                },
                            }
                            ActionControl {
                                id: "open-topic-close",
                                label: t.get(Msg::OpenTopicClose).into_owned(),
                                kind: ActionKind::Secondary,
                                onclick: move |_| {
                                    form_open.set(false);
                                    focus_target.set(Some(FocusTarget::Toggle));
                                },
                            }
                        }
                        OpenOutcomeMessage { outcome: outcome() }
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod work_mode_tests {
    use super::*;

    #[test]
    fn held_home_input_counts_only_unsent_or_unconfirmed() {
        use crate::work_mode::Held;
        assert_eq!(held_by_home(false, false), Held::default());
        assert_eq!(
            held_by_home(false, true),
            Held {
                unsent: 1,
                unconfirmed: 0
            }
        );
        for typed in [false, true] {
            assert_eq!(
                held_by_home(true, typed),
                Held {
                    unsent: 0,
                    unconfirmed: 1
                }
            );
        }
    }
}

#[cfg(test)]
mod topic_card_tests {
    use std::rc::Rc;

    use super::*;
    use crate::i18n::Text;
    use ideapot_wire::{TopicListItemWire, UiLocale};

    #[derive(Routable, Clone, PartialEq)]
    enum CardRoute {
        #[route("/")]
        Cards {},
    }

    #[component]
    fn Cards() -> Element {
        let topics = use_context::<Vec<TopicListItemWire>>();
        rsx! { TopicsList { topics: Some(Ok(topics)) } }
    }

    #[component]
    fn CardRoot(locale: UiLocale, topics: Vec<TopicListItemWire>) -> Element {
        use_hook(|| {
            dioxus::history::provide_history_context(Rc::new(
                dioxus::history::MemoryHistory::with_initial_path("/"),
            ))
        });
        use_context_provider(|| locale);
        use_context_provider(|| topics.clone());
        rsx! { Router::<CardRoute> {} }
    }

    fn render(locale: UiLocale, topics: Vec<TopicListItemWire>) -> String {
        let mut vdom = VirtualDom::new_with_props(CardRoot, CardRootProps { locale, topics });
        vdom.rebuild_in_place();
        dioxus_ssr::render(&vdom)
    }

    #[test]
    fn the_topic_list_has_one_version_gloss_above_the_rows() {
        let topics: Vec<TopicListItemWire> = (1..=3)
            .map(|n| TopicListItemWire {
                topic_id: Uuid::from_u128(n),
                title: format!("Pilot {n}"),
                version: u64::try_from(n).unwrap(),
                cursor: String::new(),
            })
            .collect();
        let html = render(UiLocale::En, topics);
        assert_eq!(html.matches("data-gloss=\"topic\"").count(), 1, "{html}");
        assert!(
            html.find("data-gloss=\"topic\"").unwrap() < html.find("<ul").unwrap(),
            "{html}"
        );
        // An empty list has no gloss.
        let empty = render(UiLocale::En, Vec::new());
        assert!(!empty.contains("data-gloss"), "{empty}");
    }

    #[test]
    fn the_topic_card_names_the_topic_version() {
        let topic = TopicListItemWire {
            topic_id: Uuid::from_u128(7),
            title: "Pilot".into(),
            version: 11,
            cursor: String::new(),
        };
        let html = render(UiLocale::En, vec![topic.clone()]);
        assert!(html.contains(">Topic v11</p>"), "{html}");
        // The card itself never says "Version"; only the one gloss above the list does.
        assert!(
            !html[html.find("<ul").unwrap()..].contains("Version"),
            "{html}"
        );
        let html = render(UiLocale::Ko, vec![topic]);
        assert!(html.contains(">맥락 v11</p>"), "{html}");
        assert!(
            !html[html.find("<ul").unwrap()..].contains("버전"),
            "{html}"
        );
        // The card's word is the context header's.
        for locale in [UiLocale::En, UiLocale::Ko] {
            let t = Text::new(locale);
            assert_eq!(
                t.get(Msg::TopicVersion(11)),
                t.get(Msg::AtTopicVersion { version: 11 })
            );
        }
    }
}

#[cfg(all(test, feature = "server"))]
mod tests {
    use super::*;
    use crate::live_updates::held_reads;
    use ideapot_wire::{ChangeKind, TopicListItemWire};

    #[derive(Clone, Copy)]
    struct Probe {
        name: &'static str,
        revision: Signal<u64>,
        view: Signal<(TopicsRead, String)>,
    }

    /// Answer `n` of the held list: one topic, the `n`-th.
    fn listed(number: usize) -> Vec<TopicListItemWire> {
        vec![TopicListItemWire {
            topic_id: Uuid::from_u128(u128::try_from(number).unwrap() + 1),
            title: format!("Topic {number}"),
            version: 1,
            cursor: String::new(),
        }]
    }

    /// The home's topic list, its reads held back.
    #[component]
    fn TopicListHarness() -> Element {
        let probe = use_context::<Probe>();
        let (topics, cursor) = use_topic_list_from(probe.revision, move |minimum| {
            held_reads::read(probe.name, minimum, listed)
        });
        let mut view = probe.view;
        if *view.peek() != (topics.clone(), cursor.clone()) {
            view.set((topics.clone(), cursor));
        }
        rsx! {
            if let Some(Ok(items)) = topics {
                for item in items {
                    p { "{item.title}" }
                }
            }
        }
    }

    fn topics_harness(name: &'static str) -> (VirtualDom, Probe, crate::live_updates::LiveState) {
        let mut dom = VirtualDom::new(TopicListHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || Probe {
            name,
            revision: Signal::new(0),
            view: Signal::new((None, String::new())),
        });
        dom.provide_root_context(probe);
        let live = dom.in_scope(ScopeId::ROOT, held_reads::live_state);
        dom.provide_root_context(live);
        dom.rebuild_in_place();
        (dom, probe, live)
    }

    #[tokio::test(flavor = "current_thread")]
    async fn the_topic_list_keeps_one_read_on_the_wire() {
        let (mut dom, probe, live) = topics_harness("topics");
        let c = |cursor: &str| Some(cursor.to_owned());
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent("topics"), [None]);
        // While it is on the wire, changes, a reset and a topic opened here
        // send nothing.
        for cursor in ["c1", "c2", "c3"] {
            held_reads::notify(
                &mut dom,
                live,
                ChangeKind::Topic,
                Uuid::from_u128(7),
                cursor,
            );
            held_reads::drive(&mut dom).await;
            assert_eq!(held_reads::on_the_wire("topics"), 1);
        }
        held_reads::reset(&mut dom, live);
        dom.in_runtime(|| {
            let mut revision = probe.revision;
            revision += 1;
        });
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent("topics").len(), 1);
        // Its answer was superseded and is not applied; exactly one more
        // request follows, with the newest minimum.
        held_reads::answer("topics");
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent("topics"), [None, c("c3")]);
        assert!(dom.in_runtime(|| probe.view.peek().0.is_none()));
        held_reads::answer("topics");
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent("topics").len(), 2);
        assert!(dom.in_runtime(|| probe.view.peek().0 == Some(Ok(listed(1)))));
        assert_eq!(dom.in_runtime(|| probe.view.peek().1.clone()), "r1");
        assert_eq!(dom.in_runtime(|| live.applied.peek().clone()), c("r1"));
    }

    #[tokio::test(flavor = "current_thread")]
    async fn a_reset_hides_the_home_topic_list_even_if_the_fresh_read_fails() {
        let name = "home topic access reset";
        let (mut dom, probe, live) = topics_harness(name);
        held_reads::drive(&mut dom).await;
        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert!(dioxus_ssr::render(&dom).contains("Topic 0"));

        held_reads::notify(&mut dom, live, ChangeKind::Topic, Uuid::from_u128(7), "c1");
        held_reads::drive(&mut dom).await;
        assert!(dioxus_ssr::render(&dom).contains("Topic 0"));
        held_reads::reset(&mut dom, live);
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::on_the_wire(name), 1);
        assert!(!dioxus_ssr::render(&dom).contains("Topic 0"));
        assert!(dom.in_runtime(|| {
            let view = probe.view.peek();
            view.0.is_none() && view.1.is_empty()
        }));

        held_reads::answer(name);
        held_reads::drive(&mut dom).await;
        assert_eq!(held_reads::sent(name).len(), 3);
        assert!(!dioxus_ssr::render(&dom).contains("Topic 1"));
        held_reads::fail(name, ideapot_wire::MessageCodeWire::Unavailable);
        held_reads::drive(&mut dom).await;
        assert!(
            dom.in_runtime(|| matches!(&*probe.view.peek(), (Some(Err(error)), cursor)
            if error.contains(&ideapot_wire::refusal_token(ideapot_wire::MessageCodeWire::Unavailable))
                && cursor.is_empty()))
        );
        let html = dioxus_ssr::render(&dom);
        assert!(
            !html.contains("Topic 0") && !html.contains("Topic 1"),
            "{html}"
        );
    }
}
