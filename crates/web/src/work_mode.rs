// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! The work mode: full work (every control, the start) or the simple view
//! (read-only). It is the browser's choice, remembered in the `ip_work_mode`
//! cookie that the page script writes on an explicit switch and the server
//! reads to draw the first page in the remembered mode. It lives in `web`
//! only: no server function, header interpretation or wire type knows it.
//!
//! * `App` keeps the choice (`WorkModeState`), above the router, so it
//!   survives moves between areas, topics and the home and the access
//!   re-checks that rebuild the shell frame. `ShellFrame` offers it to the
//!   protected screens (`WorkModeScope`); the signed-out frame has no mode.
//! * The simple view draws no write control: `ActionControl` draws nothing
//!   unless it stays (`stays_in_simple`), and forms, form regions and
//!   [`WriteRegion`]s are hidden but stay mounted, so a draft or a kept
//!   request is still there when the member returns to full work.
//! * Switching to the simple view asks first only when something would stay
//!   hidden: input not sent, or a request without a confirmed result
//!   (`HeldInputs`, which every form store and the screen states outside a
//!   store register in). Nothing is asked when returning to full work.

use std::ops::Add;

use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use crate::controls::{ActionControl, ActionKind, FeedbackMessage, Tone};
use crate::i18n::{use_text, Msg};

/// The name of the cookie that remembers the mode in the browser.
pub(crate) const WORK_MODE_COOKIE: &str = "ip_work_mode";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub(crate) enum WorkMode {
    /// Every control, as the screens draw them (the start).
    #[default]
    Full,
    /// Read-only.
    Simple,
}

impl WorkMode {
    /// The cookie value.
    pub(crate) fn tag(self) -> &'static str {
        match self {
            Self::Full => "full",
            Self::Simple => "simple",
        }
    }

    #[cfg(any(feature = "server", test))]
    fn parse(value: &str) -> Self {
        match value {
            "simple" => Self::Simple,
            _ => Self::Full,
        }
    }

    /// The mode of the `ip_work_mode` cookie among the values of every `Cookie`
    /// header field (the same rule as the locale cookie): the first occurrence
    /// in field order wins; absent or unknown is full work.
    #[cfg(any(feature = "server", test))]
    pub(crate) fn from_cookie_fields<'a>(fields: impl IntoIterator<Item = &'a str>) -> Self {
        fields
            .into_iter()
            .flat_map(|field| field.split(';'))
            .filter_map(|pair| pair.trim().split_once('='))
            .find_map(|(name, value)| (name == WORK_MODE_COOKIE).then_some(value))
            .map_or_else(Self::default, Self::parse)
    }
}

/// The work mode cookie of the current server request; full work outside a
/// request. Only `App` calls this, inside `use_server_cached`, so SSR and the
/// client share one value.
#[cfg(feature = "server")]
pub(crate) fn request_work_mode() -> WorkMode {
    let Some(context) = dioxus::fullstack::FullstackContext::current() else {
        return WorkMode::default();
    };
    let parts = context.parts_mut();
    WorkMode::from_cookie_fields(
        parts
            .headers
            .get_all("cookie")
            .iter()
            .filter_map(|value| value.to_str().ok()),
    )
}

/// Outside the server build there is no request to read; the client gets the
/// server's value through `use_server_cached`, and tests mount a provider.
#[cfg(not(feature = "server"))]
pub(crate) fn request_work_mode() -> WorkMode {
    WorkMode::default()
}

/// The browser's choice, kept by `App` (above the router and the shell
/// frame).
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct WorkModeState {
    pub(crate) chosen: Signal<WorkMode>,
}

/// What the signed-in frame offers the screens: the choice, and whether it
/// applies. The signed-out frame (the sign-in screen) has no work mode.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct WorkModeScope {
    pub(crate) chosen: Signal<WorkMode>,
    pub(crate) applies: Signal<bool>,
}

/// The choice `App` provided; full work (a fresh signal) when no provider is
/// mounted (a test).
pub(crate) fn use_chosen_mode() -> Signal<WorkMode> {
    let provided = try_use_context::<WorkModeState>();
    use_hook(|| provided.map_or_else(|| Signal::new(WorkMode::Full), |state| state.chosen))
}

/// Whether the screen is drawn read-only. Only the signed-in frame provides
/// the scope; without it (the sign-in screen, a test) nothing is hidden.
pub(crate) fn use_simple_view() -> bool {
    try_use_context::<WorkModeScope>()
        .is_some_and(|scope| (scope.applies)() && (scope.chosen)() == WorkMode::Simple)
}

/// What the simple view would hide: forms with input the member has not sent,
/// and sent requests whose result is not confirmed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct Held {
    pub(crate) unsent: u32,
    pub(crate) unconfirmed: u32,
}

impl Add for Held {
    type Output = Held;

    fn add(self, other: Held) -> Held {
        Held {
            unsent: self.unsent + other.unsent,
            unconfirmed: self.unconfirmed + other.unconfirmed,
        }
    }
}

/// Sources held by one shell frame. Reading the total subscribes only
/// while the confirmation is open, including to sources mounting or dropping.
#[derive(Clone, Copy)]
pub(crate) struct HeldInputs {
    sources: Signal<Vec<(u64, Callback<(), Held>)>>,
    next: Signal<u64>,
}

impl Default for HeldInputs {
    fn default() -> Self {
        Self {
            sources: Signal::new(Vec::new()),
            next: Signal::new(0),
        }
    }
}

impl HeldInputs {
    pub(crate) fn total(&self) -> Held {
        self.sources
            .read()
            .iter()
            .map(|(_, source)| source.call(()))
            .fold(Held::default(), Add::add)
    }

    fn register(mut self, source: Callback<(), Held>) -> u64 {
        let id = *self.next.peek();
        self.next.set(id + 1);
        self.sources.write().push((id, source));
        id
    }

    fn forget(mut self, id: u64) {
        // The owning frame may already be dropping with its children.
        if let Ok(mut sources) = self.sources.try_write() {
            sources.retain(|(known, _)| *known != id);
        }
    }
}

/// Registers what this component holds with the frame's [`HeldInputs`] while
/// it is mounted. Without a frame (a test) nothing is registered.
pub(crate) fn use_held_input(source: impl FnMut() -> Held + 'static) {
    let registry = try_use_context::<HeldInputs>();
    let mut source = source;
    let callback = use_callback(move |()| source());
    let id = use_hook(move || registry.map(|registry| registry.register(callback)));
    use_drop(move || {
        if let (Some(registry), Some(id)) = (registry, id) {
            registry.forget(id);
        }
    });
}

/// What pressing the switch does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum SwitchStep {
    To(WorkMode),
    Ask(Held),
}

/// Going to the simple view asks first only when something is held; going
/// back to full work never asks.
pub(crate) fn switch_step(current: WorkMode, held: Held) -> SwitchStep {
    match current {
        WorkMode::Simple => SwitchStep::To(WorkMode::Full),
        WorkMode::Full if held.unsent == 0 && held.unconfirmed == 0 => {
            SwitchStep::To(WorkMode::Simple)
        }
        WorkMode::Full => SwitchStep::Ask(held),
    }
}

/// Applies a mode: the choice, the cookie, the announcement, the focus on the
/// switch (the same element, renamed). It is no navigation and reads nothing.
fn apply(
    mut chosen: Signal<WorkMode>,
    mut announced: Signal<u64>,
    mut asking: Signal<bool>,
    next: WorkMode,
) {
    chosen.set(next);
    crate::section_scroll::remember_work_mode(next);
    announced += 1;
    asking.set(false);
    crate::section_scroll::focus_element_in_view_when_settled("work-mode-switch");
}

/// The mode area: the current mode, the switch, in the simple view the note
/// that points back to full work, and, while the member decides, what the
/// simple view would hide. It is the last child of the context header's
/// control bar on a topic surface and a standalone area (never inside
/// `main`) on the screens without a header; its ids are all `work-mode…`
/// (not a form's `base`, so no suffix of a form's ids collides:
/// `work-mode-note` is not a form note).
#[component]
pub(crate) fn WorkModeControl() -> Element {
    let t = use_text();
    let scope = try_use_context::<WorkModeScope>();
    let registry = try_use_context::<HeldInputs>();
    let announced = use_signal(|| 0_u64);
    let mut asking = use_signal(|| false);
    let mode = scope.map_or(WorkMode::Full, |scope| (scope.chosen)());
    let simple = mode == WorkMode::Simple;
    let (state, switch) = match mode {
        WorkMode::Full => (Msg::WorkModeFull, Msg::WorkModeToSimple),
        WorkMode::Simple => (Msg::WorkModeSimple, Msg::WorkModeToFull),
    };
    let state_text = t.get(state).into_owned();
    // The count is read only while asking, so the header is not drawn again
    // with every key typed; while asking it follows what the sources read.
    let held =
        (asking() && !simple).then(|| registry.as_ref().map(HeldInputs::total).unwrap_or_default());
    let switch_registry = registry;
    rsx! {
        div {
            id: "work-mode",
            class: "work-mode",
            role: "group",
            "aria-label": "{t.get(Msg::WorkModeLabel)}",
            p { id: "work-mode-state", class: "work-mode__state", "{state_text}" }
            if simple {
                p { id: "work-mode-note", class: "work-mode__note", "{t.get(Msg::WorkModeSimpleNote)}" }
            }
            ActionControl {
                id: "work-mode-switch",
                label: t.get(switch).into_owned(),
                kind: ActionKind::Secondary,
                stays_in_simple: true,
                described_by: simple.then(|| "work-mode-note".to_owned()),
                expanded: held.map(|_| true),
                controls: held.map(|_| "work-mode-confirm".to_owned()),
                onclick: move |_| {
                    let Some(scope) = scope else { return };
                    if asking() {
                        asking.set(false);
                        crate::section_scroll::focus_element_in_view_when_settled("work-mode-switch");
                        return;
                    }
                    let held = switch_registry
                        .as_ref()
                        .map(HeldInputs::total)
                        .unwrap_or_default();
                    match switch_step((scope.chosen)(), held) {
                        SwitchStep::To(next) => apply(scope.chosen, announced, asking, next),
                        SwitchStep::Ask(_) => {
                            asking.set(true);
                            crate::section_scroll::focus_element_when_settled("work-mode-stay");
                        }
                    }
                },
            }
            // Said only after an explicit switch (the number is the key), so
            // drawing the area again — first render, the move between the
            // header and the standalone place — announces nothing.
            p {
                id: "work-mode-announce",
                class: "visually-hidden",
                role: "status",
                if announced() > 0 {
                    span { key: "{announced}", "{state_text}" }
                }
            }
            if let Some(held) = held {
                section {
                    id: "work-mode-confirm",
                    class: "work-mode__confirm",
                    "aria-label": "{t.get(Msg::WorkModeAskLabel)}",
                    if held.unsent > 0 {
                        FeedbackMessage {
                            id: "work-mode-unsent",
                            tone: Tone::Warning,
                            text: t.get(Msg::WorkModeUnsent { forms: held.unsent }).into_owned(),
                        }
                    }
                    if held.unconfirmed > 0 {
                        FeedbackMessage {
                            id: "work-mode-unconfirmed",
                            tone: Tone::Warning,
                            text: t.get(Msg::WorkModeUnconfirmed { requests: held.unconfirmed }).into_owned(),
                        }
                    }
                    div { class: "action-row",
                        ActionControl {
                            id: "work-mode-keep",
                            label: t.get(Msg::WorkModeKeep).into_owned(),
                            kind: ActionKind::Primary,
                            stays_in_simple: true,
                            onclick: move |_| {
                                if let Some(scope) = scope {
                                    apply(scope.chosen, announced, asking, WorkMode::Simple);
                                }
                            },
                        }
                        ActionControl {
                            id: "work-mode-stay",
                            label: t.get(Msg::WorkModeStay).into_owned(),
                            kind: ActionKind::Secondary,
                            stays_in_simple: true,
                            onclick: move |_| {
                                asking.set(false);
                                crate::section_scroll::focus_element_in_view_when_settled("work-mode-switch");
                            },
                        }
                    }
                }
            }
        }
    }
}

/// A write area that is not a form: hidden in the simple view but mounted, so
/// what it holds (a selection, a preview, an editor) is there when the member
/// returns to full work.
#[component]
pub(crate) fn WriteRegion(children: Element) -> Element {
    let simple = use_simple_view();
    rsx! {
        div {
            class: "write-region",
            hidden: simple,
            "data-work-mode-hidden": simple.then_some("true"),
            {children}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::ModeHarness;
    use dioxus::dioxus_core::{AttributeValue, ElementId, Mutation};
    use std::collections::BTreeMap;
    use std::rc::Rc;

    #[test]
    fn the_mode_cookie_is_read_from_every_field_first_match_wins_unknown_is_full() {
        for (fields, expected) in [
            (vec![], WorkMode::Full),
            (vec!["ip_work_mode=full"], WorkMode::Full),
            (vec!["ip_work_mode=simple"], WorkMode::Simple),
            (vec!["ip_work_mode=bogus"], WorkMode::Full),
            (vec!["x_ip_work_mode=simple"], WorkMode::Full),
            (
                vec!["session=x", "other=y; ip_work_mode=simple"],
                WorkMode::Simple,
            ),
            (
                vec!["ip_work_mode=simple; ip_work_mode=full"],
                WorkMode::Simple,
            ),
            (
                vec!["ip_work_mode=bogus", "ip_work_mode=simple"],
                WorkMode::Full,
            ),
        ] {
            assert_eq!(
                WorkMode::from_cookie_fields(fields.clone()),
                expected,
                "{fields:?}"
            );
        }
    }

    #[test]
    fn the_mode_tag_round_trips() {
        for mode in [WorkMode::Full, WorkMode::Simple] {
            assert_eq!(
                WorkMode::from_cookie_fields([format!("ip_work_mode={}", mode.tag()).as_str()]),
                mode
            );
        }
    }

    #[test]
    fn switch_step_asks_only_when_something_is_held() {
        assert_eq!(
            switch_step(WorkMode::Full, Held::default()),
            SwitchStep::To(WorkMode::Simple)
        );
        for held in [
            Held {
                unsent: 1,
                unconfirmed: 0,
            },
            Held {
                unsent: 0,
                unconfirmed: 1,
            },
        ] {
            assert_eq!(switch_step(WorkMode::Full, held), SwitchStep::Ask(held));
            assert_eq!(
                switch_step(WorkMode::Simple, held),
                SwitchStep::To(WorkMode::Full)
            );
        }
    }

    #[derive(Clone, Copy)]
    struct Probe {
        chosen: Signal<WorkMode>,
        held: Signal<Held>,
        shown: Signal<bool>,
        registry: HeldInputs,
    }

    #[component]
    fn Source() -> Element {
        let probe = use_context::<Probe>();
        use_held_input(move || (probe.held)());
        rsx! { p { "source" } }
    }

    #[component]
    fn Harness() -> Element {
        let probe = use_context::<Probe>();
        let applies = use_signal(|| true);
        use_context_provider(|| WorkModeScope {
            chosen: probe.chosen,
            applies,
        });
        use_context_provider(|| probe.registry);
        rsx! {
            WorkModeControl {}
            if (probe.shown)() { Source {} }
            WriteRegion { input { id: "kept-input", value: "member draft" } }
        }
    }

    fn dom(held: Held) -> (VirtualDom, Probe, BTreeMap<String, ElementId>) {
        dom_in(held, ideapot_wire::UiLocale::En)
    }

    fn dom_in(
        held: Held,
        locale: ideapot_wire::UiLocale,
    ) -> (VirtualDom, Probe, BTreeMap<String, ElementId>) {
        let mut dom = VirtualDom::new(Harness);
        let probe = dom.in_scope(ScopeId::ROOT, || Probe {
            chosen: Signal::new(WorkMode::Full),
            held: Signal::new(held),
            shown: Signal::new(true),
            registry: HeldInputs::default(),
        });
        dom.provide_root_context(probe);
        dom.provide_root_context(locale);
        let mut ids = BTreeMap::new();
        update_ids(&mut ids, dom.rebuild_to_vec());
        (dom, probe, ids)
    }

    fn update_ids(
        ids: &mut BTreeMap<String, ElementId>,
        mutations: dioxus::dioxus_core::Mutations,
    ) {
        for edit in mutations.edits {
            if let Mutation::SetAttribute {
                name: "id",
                value: AttributeValue::Text(value),
                id,
                ..
            } = edit
            {
                ids.insert(value, id);
            }
        }
    }

    fn press(dom: &mut VirtualDom, ids: &mut BTreeMap<String, ElementId>, id: &str) {
        use dioxus::html::{PlatformEventData, SerializedHtmlEventConverter, SerializedMouseData};
        dioxus::html::set_event_converter(Box::new(SerializedHtmlEventConverter));
        let event = PlatformEventData::new(Box::new(SerializedMouseData::default()));
        dom.runtime().handle_event(
            "click",
            Event::new(Rc::new(event), true).into_any(),
            ids[id],
        );
        update_ids(ids, dom.render_immediate_to_vec());
    }

    fn announce(html: &str) -> &str {
        let at = html
            .find("id=\"work-mode-announce\"")
            .expect("announcement exists");
        let text = &html[at..];
        &text[text.find('>').unwrap() + 1..text.find("</p>").unwrap()]
    }

    #[test]
    fn the_mode_is_announced_only_after_an_explicit_switch() {
        let (mut dom, _, mut ids) = dom(Held::default());
        assert_eq!(announce(&dioxus_ssr::render(&dom)), "");
        press(&mut dom, &mut ids, "work-mode-switch");
        let html = dioxus_ssr::render(&dom);
        assert!(
            announce(&html).contains("Work mode: Simple view · read-only"),
            "{html}"
        );
        let (fresh, _, _) = self::dom(Held::default());
        assert_eq!(announce(&dioxus_ssr::render(&fresh)), "");
    }

    #[test]
    fn the_registry_forgets_a_source_that_is_dropped() {
        let (mut dom, mut probe, _) = dom(Held {
            unsent: 1,
            unconfirmed: 0,
        });
        assert_eq!(dom.in_runtime(|| probe.registry.total()).unsent, 1);
        dom.in_runtime(|| probe.shown.set(false));
        dom.render_immediate_to_vec();
        assert_eq!(dom.in_runtime(|| probe.registry.total()), Held::default());
    }

    #[test]
    fn switching_with_held_input_asks_first_and_stay_changes_nothing() {
        use crate::section_scroll::{FocusRequest, FOCUS_REQUESTS, REMEMBERED_WORK_MODES};
        FOCUS_REQUESTS.with(|requests| requests.borrow_mut().clear());
        REMEMBERED_WORK_MODES.with(|modes| modes.borrow_mut().clear());
        let (mut dom, probe, mut ids) = dom(Held {
            unsent: 2,
            unconfirmed: 1,
        });
        press(&mut dom, &mut ids, "work-mode-switch");
        assert_eq!(
            FOCUS_REQUESTS.with(|requests| requests.borrow().last().cloned()),
            Some(FocusRequest::Element("work-mode-stay".into()))
        );
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("id=\"work-mode-confirm\""), "{html}");
        for (id, sentence) in [
            (
                "work-mode-unsent",
                "2 form(s) have input you have not sent.",
            ),
            (
                "work-mode-unconfirmed",
                "1 sent request(s) have no confirmed result yet.",
            ),
        ] {
            let region = &html[html.find(&format!("id=\"{id}\"")).unwrap()..];
            let region = &region[..region.find("</p>").unwrap()];
            assert!(
                region.contains("role=\"alert\"") && region.contains(sentence),
                "{region}"
            );
        }
        assert!(
            html.contains("aria-controls=\"work-mode-confirm\""),
            "{html}"
        );
        assert_eq!(dom.in_runtime(|| (probe.chosen)()), WorkMode::Full);
        press(&mut dom, &mut ids, "work-mode-stay");
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("id=\"work-mode-confirm\""), "{html}");
        assert_eq!(announce(&html), "");
        assert_eq!(dom.in_runtime(|| (probe.chosen)()), WorkMode::Full);
        assert_eq!(
            FOCUS_REQUESTS.with(|requests| requests.borrow().last().cloned()),
            Some(FocusRequest::Element("work-mode-switch".into()))
        );
        assert!(REMEMBERED_WORK_MODES.with(|modes| modes.borrow().is_empty()));
    }

    #[test]
    fn keep_switches_and_the_forms_come_back_on_full_work() {
        let (mut dom, probe, mut ids) = dom(Held {
            unsent: 1,
            unconfirmed: 0,
        });
        press(&mut dom, &mut ids, "work-mode-switch");
        press(&mut dom, &mut ids, "work-mode-keep");
        let html = dioxus_ssr::render(&dom);
        assert!(html.contains("data-work-mode-hidden=\"true\""), "{html}");
        assert!(html.contains("value=\"member draft\""), "{html}");
        assert_eq!(dom.in_runtime(|| (probe.chosen)()), WorkMode::Simple);
        press(&mut dom, &mut ids, "work-mode-switch");
        let html = dioxus_ssr::render(&dom);
        assert!(!html.contains("data-work-mode-hidden"), "{html}");
        assert!(html.contains("value=\"member draft\""), "{html}");
        assert!(!html.contains("id=\"work-mode-confirm\""), "{html}");
    }

    #[test]
    fn a_write_region_is_hidden_but_mounted() {
        for mode in [WorkMode::Full, WorkMode::Simple] {
            let html = dioxus_ssr::render_element(rsx! {
                ModeHarness { mode, WriteRegion { input { value: "retained" } } }
            });
            assert!(html.contains("value=\"retained\""), "{html}");
            assert_eq!(
                html.contains("data-work-mode-hidden=\"true\""),
                mode == WorkMode::Simple,
                "{html}"
            );
            assert_eq!(html.contains(" hidden"), mode == WorkMode::Simple, "{html}");
        }
    }

    #[test]
    fn the_work_mode_region_renders_korean() {
        let (mut dom, _, mut ids) = dom_in(
            Held {
                unsent: 2,
                unconfirmed: 1,
            },
            ideapot_wire::UiLocale::Ko,
        );
        let full = dioxus_ssr::render(&dom);
        assert!(
            full.contains("작업 모드: 전체작업") && full.contains("간단보기로 전환"),
            "{full}"
        );
        press(&mut dom, &mut ids, "work-mode-switch");
        let ask = dioxus_ssr::render(&dom);
        for sentence in [
            "간단보기로 전환하기 전에",
            "보내지 않은 입력이 있는 양식이 2개 있습니다.",
            "보낸 요청 1개의 결과가 아직 확인되지 않았습니다.",
            "입력을 두고 전환",
            "전체작업에 머물기",
        ] {
            assert!(ask.contains(sentence), "{ask}");
        }
        assert!(!ask.contains("Work mode"), "{ask}");
        assert_eq!(ask.matches("role=\"alert\"").count(), 2, "{ask}");
        press(&mut dom, &mut ids, "work-mode-keep");
        let simple = dioxus_ssr::render(&dom);
        assert!(
            simple.contains("작업 모드: 간단보기 · 읽기 전용"),
            "{simple}"
        );
        assert!(simple.contains("간단보기는 읽기 전용입니다."), "{simple}");
        assert!(simple.contains("전체작업으로 전환"), "{simple}");
        assert!(!simple.contains("Work mode"), "{simple}");
    }
}
