//! Bringing a section of a screen into view once the screen has drawn it.

use dioxus::prelude::*;

/// Scrolls the element with `id` into view as soon as it is shown (polled for
/// about two seconds). The router's history push does not scroll to a fragment
/// the way a document navigation does, and a screen draws its sections after its
/// read completes. A record inside the official view's hidden exploration
/// content is an explicit request to see it: the exploration view is chosen
/// (once) and the choice stays until the reader picks the official view again.
pub(crate) fn scroll_into_view_when_drawn(id: &str) {
    let _ = document::eval(&scroll_into_view_script(id));
}

/// The scroll script. A target the simple view hides (`data-work-mode-hidden`)
/// is given up without choosing the exploration view: the mode is not a
/// reason to change what the reader is looking at.
fn scroll_into_view_script(id: &str) -> String {
    format!(crate::machine_text::JS_SCROLL_INTO_VIEW_SCRIPT!(), id = id)
}

/// Scrolls to the element the address's fragment names, as soon as it is
/// shown. A document load or a router move to an address with a fragment lands
/// on a screen that draws its records after its read, so the browser's own
/// jump finds nothing. A target inside hidden content (the official view)
/// chooses the exploration view first, as `scroll_into_view_when_drawn` does.
pub(crate) fn scroll_to_location_hash_when_drawn() {
    let _ = document::eval(crate::machine_text::JS_LOCATION_HASH_SCRIPT);
}

/// Whether the element is shown: no ancestor (or the element) carries the
/// `hidden` attribute, which is how the official view keeps exploration
/// content mounted.
#[cfg(feature = "web")]
pub(crate) fn is_shown(element: &web_sys::Element) -> bool {
    element
        .closest(crate::machine_text::HIDDEN_SELECTOR)
        .ok()
        .flatten()
        .is_none()
}

/// Focuses the first field (text field, input or choice) inside the element
/// `container_id` once the renderer has shown it (a hidden element cannot take
/// focus); see [`focus_first_field_script`].
pub(crate) fn focus_first_field_when_shown(container_id: &str) {
    #[cfg(test)]
    FOCUS_REQUESTS.with(|asked| {
        asked
            .borrow_mut()
            .push(FocusRequest::FirstField(container_id.to_owned()));
    });
    let _ = document::eval(&focus_first_field_script(container_id));
}

/// The script that focuses the first field inside the element
/// `container_id` after two animation frames, in document order. Of a group
/// of radios the chosen one is the field (it is the group's one tab stop);
/// a group with none chosen yet (a judgment not made) is entered at its first
/// radio that can take the focus. A control that cannot take it is not a
/// field: one disabled itself or by its fieldset (a summary form whose first
/// question is history), or one not shown (a `hidden` ancestor, no box, or
/// invisible) — so a hidden chosen radio leaves its group to its first
/// usable radio, and a group with none usable leaves the focus to the next
/// field. A control the focus does not land on hands it to the next one.
fn focus_first_field_script(container_id: &str) -> String {
    format!(
        crate::machine_text::JS_FOCUS_FIRST_FIELD_SCRIPT!(),
        container_id = container_id
    )
}

/// The script that focuses the form control `id` after two animation frames:
/// the control itself, or for a group its first ENABLED input (a disabled
/// input cannot take the focus, so a group whose first Q&A is history would
/// leave it on the submit), or the group itself when it has none (a group
/// marked invalid takes the focus programmatically).
fn focus_field_script(id: &str) -> String {
    format!(crate::machine_text::JS_FOCUS_FIELD_SCRIPT!(), id = id)
}

/// Focuses the form control `id` once the renderer has drawn its error state
/// (two animation frames later; see [`focus_field_script`]).
pub(crate) fn focus_field_when_drawn(id: &str) {
    let _ = document::eval(&focus_field_script(id));
}

/// The script that focuses the element `id` after two animation frames: it
/// opens every `details` that holds the element first (a record a collapsed
/// history holds is a record the focus must still reach), and says whether
/// the focus landed. An element that is missing or has a `hidden` ancestor
/// is left for a later try. A person who has since moved into a text field
/// (the next form they opened while the read that holds the record was on
/// its way) keeps the focus: the wait ends there, nothing is stolen. The
/// attempt belongs to `scope`: once the scope is cancelled (its component
/// is gone) the callback the browser still holds does nothing, so it never
/// focuses what a later mount of the screen has drawn.
fn focus_when_shown_script(id: &str, scope: &str) -> String {
    format!(
        crate::machine_text::JS_FOCUS_WHEN_SHOWN_SCRIPT!(),
        id = id,
        scope = scope
    )
}

/// The script that ends every attempt of `scope` that has not run yet.
fn cancel_focus_script(scope: &str) -> String {
    format!(
        crate::machine_text::JS_CANCEL_FOCUS_SCRIPT!(),
        scope = scope
    )
}

static NEXT_FOCUS_SCOPE: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

#[cfg(test)]
thread_local! {
    /// The scopes cancelled so far, for tests.
    pub(crate) static CANCELLED_FOCUS_SCOPES: std::cell::RefCell<Vec<String>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// The focus moves asked for so far, for tests.
    pub(crate) static FOCUS_REQUESTS: std::cell::RefCell<Vec<FocusRequest>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

#[cfg(test)]
thread_local! {
    /// The work modes written to the cookie so far, for tests.
    pub(crate) static REMEMBERED_WORK_MODES: std::cell::RefCell<Vec<crate::work_mode::WorkMode>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// A focus move asked for (see [`FOCUS_REQUESTS`]).
#[cfg(test)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum FocusRequest {
    /// The first field inside the element (`focus_first_field_when_shown`).
    FirstField(String),
    /// The element itself (`focus_element_when_settled`).
    Element(String),
}

/// The focus attempts one mounted component schedules: its own scope, cancelled
/// when the component is dropped (see [`use_focus_scope`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct FocusScope(String);

/// A focus scope for the calling component; the attempts it has not yet run
/// end when the component goes.
pub(crate) fn use_focus_scope() -> FocusScope {
    let scope = use_hook(|| {
        FocusScope(format!(
            "focus-scope-{}",
            NEXT_FOCUS_SCOPE.fetch_add(1, std::sync::atomic::Ordering::Relaxed)
        ))
    });
    let leaving = scope.clone();
    use_drop(move || leaving.cancel());
    scope
}

impl FocusScope {
    /// Focuses the element `id` when it is shown (see [`focus_when_shown_script`])
    /// and says whether the focus landed; a cancelled scope says no.
    pub(crate) async fn focus_when_shown(&self, id: &str) -> bool {
        let mut eval = document::eval(&focus_when_shown_script(id, &self.0));
        eval.recv::<bool>().await.unwrap_or(false)
    }

    /// Ends the attempts of this scope that have not run yet.
    pub(crate) fn cancel(&self) {
        #[cfg(test)]
        CANCELLED_FOCUS_SCOPES.with(|cancelled| cancelled.borrow_mut().push(self.0.clone()));
        let _ = document::eval(&cancel_focus_script(&self.0));
    }
}

thread_local! {
    /// How many explicit focus handoffs (the work mode switch) this document
    /// has made; see [`handoff_epoch`].
    static HANDOFF_EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

/// The count of explicit focus handoffs so far. A request remembers it when
/// it is sent: an answer that finds it changed arrives after the member
/// moved the focus on purpose, and must not take it back.
pub(crate) fn handoff_epoch() -> u64 {
    HANDOFF_EPOCH.with(std::cell::Cell::get)
}

fn bump_handoff() {
    HANDOFF_EPOCH.with(|epoch| epoch.set(epoch.get().wrapping_add(1)));
}

/// The script that focuses the element `id` after two animation frames,
/// unless an explicit handoff (see [`focus_element_in_view_script`]) came
/// after it was asked for.
fn focus_element_script(id: &str) -> String {
    format!(crate::machine_text::JS_FOCUS_ELEMENT_SCRIPT!(), id = id)
}

/// The script of an explicit handoff of the focus (the work mode switch): it
/// bumps the document's handoff count at once, so every focus request made
/// before it that has not focused yet (a record landing, its retries,
/// [`focus_element_script`]) ends without focusing. Requests made after it
/// take the new count and are not affected.
fn focus_element_in_view_script(id: &str) -> String {
    format!(
        crate::machine_text::JS_FOCUS_ELEMENT_IN_VIEW_SCRIPT!(),
        id = id
    )
}

/// Focuses the element `id` once the renderer has settled.
pub(crate) fn focus_element_when_settled(id: &str) {
    #[cfg(test)]
    FOCUS_REQUESTS.with(|asked| {
        asked
            .borrow_mut()
            .push(FocusRequest::Element(id.to_owned()))
    });
    let _ = document::eval(&focus_element_script(id));
}

/// [`focus_element_when_settled`], then scrolls the element to the nearest edge
/// of its scroller when it is not wholly in view. `focus()` does not scroll an
/// element that already has the focus, so a control that stays focused while
/// the layout around it grows (the work mode switch, whose note and header grow
/// with the mode) would otherwise end past the window's edge. The scroller's
/// scroll padding keeps the focus ring clear of the edge.
pub(crate) fn focus_element_in_view_when_settled(id: &str) {
    #[cfg(test)]
    FOCUS_REQUESTS.with(|asked| {
        asked
            .borrow_mut()
            .push(FocusRequest::Element(id.to_owned()))
    });
    bump_handoff();
    let _ = document::eval(&focus_element_in_view_script(id));
}

/// The script that focuses the first of the elements `ids` that is there,
/// shown (no `hidden` ancestor: a closed panel's controls are not) and able
/// to take the focus, after two animation frames; the ones after it are left.
fn focus_first_present_script(ids: &[&str]) -> String {
    let list = ids
        .iter()
        .map(|id| format!("'{id}'"))
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        crate::machine_text::JS_FOCUS_FIRST_PRESENT_SCRIPT!(),
        list = list
    )
}

/// Focuses the first of the elements `ids` that is there and shown, once the
/// renderer has settled (the control that opened a preview, or, when it is
/// gone or hidden, the panel's heading, or the header's button for the panel).
pub(crate) fn focus_first_present_when_settled(ids: &[&str]) {
    let _ = document::eval(&focus_first_present_script(ids));
}

/// Makes the address fragment open the evidence disclosure (`relied-evidence`)
/// and every disclosure inside it that holds the record (the other claims of
/// the decision screen), when it names a claim or an objection inside it, now and on every later
/// `hashchange`, then scrolls to the record once it exists. The handler is
/// bound once per document; each call re-points it at the current screen.
pub(crate) fn reveal_fragment_in_relied_evidence() {
    let _ = document::eval(crate::machine_text::JS_REVEAL_SCRIPT);
}

/// Opens the evidence disclosure for the record `id` and scrolls to it.
pub(crate) fn reveal_record_in_relied_evidence(id: &str) {
    let _ = document::eval(&format!("window.__ipReveal && window.__ipReveal('{id}');"));
}

/// Remembers the work mode in the browser: the cookie the server reads to
/// draw the next page in the same mode. Only the two tokens of
/// [`WorkMode::tag`] are written (no input reaches the script); the script
/// writes the cookie, so it is not `HttpOnly`.
pub(crate) fn remember_work_mode(mode: crate::work_mode::WorkMode) {
    #[cfg(test)]
    REMEMBERED_WORK_MODES.with(|asked| asked.borrow_mut().push(mode));
    let _ = document::eval(&remember_work_mode_script(mode));
}

fn remember_work_mode_script(mode: crate::work_mode::WorkMode) -> String {
    format!(
        crate::machine_text::JS_REMEMBER_WORK_MODE_SCRIPT!(),
        crate::work_mode::WORK_MODE_COOKIE,
        mode.tag()
    )
}

/// Focuses the screen wrapper (`#main-content`) after the browser and the
/// renderer have settled: a fragment navigation blurs the active element, and
/// the destination draws after the click, so a focus call made during the click
/// is lost. Two animation frames later it sticks; nothing scrolls.
pub(crate) fn focus_main_when_settled() {
    let _ = document::eval(
        "requestAnimationFrame(() => requestAnimationFrame(() => document.getElementById('main-content')?.focus({ preventScroll: true })));",
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_focus_script_opens_the_disclosures_that_hold_the_element() {
        let script = focus_when_shown_script("check-7", "scope-1");
        let element = script.find("getElementById('check-7')").unwrap();
        let opens = script
            .find("d.open = true")
            .expect("the script must open every ancestor details");
        let focus = script.find("element.focus()").unwrap();
        // It looks the element up, opens the disclosures, then focuses.
        assert!(element < opens && opens < focus, "{script}");
        assert!(script.contains("closest('details')"), "{script}");
        assert!(script.contains("closest('[hidden]')"), "{script}");
    }

    #[test]
    fn a_landing_never_steals_the_focus_from_a_field_being_edited() {
        let script = focus_when_shown_script("qa-1", "scope-1");
        let guard = script
            .find("const editing = document.activeElement;")
            .expect("guard");
        // The editing branch is the one after the guard (the handoff check
        // before it also sends true, for a different reason).
        let ends = guard
            + script[guard..]
                .find("dioxus.send(true); return;")
                .expect("the wait ends");
        let focus = script.find("element.focus()").expect("focus");
        // The check comes before the focus, and ends the wait (true) rather
        // than leaving it for a later try.
        assert!(guard < ends && ends < focus, "{script}");
        // Text-entry controls only: a button, a checkbox or a radio does not hold it.
        for kind in [
            "textarea",
            "select",
            ":not([type=button])",
            ":not([type=submit])",
            ":not([type=checkbox])",
            ":not([type=radio])",
        ] {
            assert!(script[guard..ends].contains(kind), "{kind}: {script}");
        }
    }

    #[test]
    fn the_first_present_focus_tries_ids_in_order_skipping_hidden_and_stopping_at_a_landing() {
        let script = focus_first_present_script(&["share-qa-1", "private-ai-heading", "toggle"]);
        // In the order given.
        assert!(
            script.contains("['share-qa-1', 'private-ai-heading', 'toggle']"),
            "{script}"
        );
        // A hidden element (a closed panel's control) is not tried; one that
        // took the focus ends the search, one that did not lets it go on.
        let hidden = script.find("!element.closest('[hidden]')").expect("hidden");
        let focus = script.find("element.focus()").expect("focus");
        let landed = script
            .find("if (document.activeElement === element) return;")
            .expect("landed");
        assert!(hidden < focus && focus < landed, "{script}");
    }

    #[test]
    fn the_last_candidate_is_reached_when_every_earlier_one_is_absent() {
        let script =
            focus_first_present_script(&["gone", "private-facilitator-toggle", "main-content"]);
        // Each missing or hidden element is passed over (the loop goes on),
        // so the last one is tried once the others fail to take the focus.
        assert!(
            script.contains("if (element && !element.closest('[hidden]'))"),
            "{script}"
        );
        assert!(
            script.contains("'gone', 'private-facilitator-toggle', 'main-content']"),
            "{script}"
        );
        // Nothing returns before the loop has tried them all but a landing.
        assert_eq!(script.matches("return;").count(), 1, "{script}");
    }

    #[test]
    fn opening_a_form_focuses_its_first_field_and_enters_an_unchosen_group_at_its_first_radio() {
        let script = focus_first_field_script("state-judgment-1-form");
        assert!(
            script.contains("document.getElementById('state-judgment-1-form')"),
            "{script}"
        );
        // Whether a control can take the focus: not disabled (itself or by its
        // fieldset) and shown (no `hidden` ancestor, a box, visible).
        let usable = script
            .find("const usable = control => !control.matches(':disabled') && !control.closest('[hidden]') && (control.checkVisibility ? control.checkVisibility({ visibilityProperty: true }) : control.getClientRects().length > 0);")
            .expect("what can take the focus");
        // A radio's group is made of its usable radios only, so a hidden
        // chosen radio is not the chosen one and a hidden first radio is not
        // the fallback.
        let group = script
            .find("radio.name === name && usable(radio)")
            .expect("the radio's group: same name, usable");
        // Every control of the region in document order; one that cannot
        // take the focus is passed over.
        let walk = script
            .find("for (const control of container.querySelectorAll('textarea, input, select'))")
            .expect("the controls in document order");
        let skipped = script
            .find("if (!usable(control)) continue;")
            .expect("an unusable control is passed over");
        // A radio is the field only as its group's tab stop: the chosen one,
        // or, with none chosen, the group's first radio that can take it.
        let chosen = script
            .find("const chosen = group.find(radio => radio.checked);")
            .expect("the chosen radio first");
        let fallback = script
            .find("if ((chosen ?? group[0]) !== control) continue;")
            .expect("an unchosen group is entered at its first radio");
        // The search ends only once the focus landed; otherwise the next
        // control is tried.
        let focus = script
            .find("control.focus(); if (document.activeElement === control) return;")
            .expect("the focus, and the search ends only where it landed");
        assert!(
            usable < group
                && group < walk
                && walk < skipped
                && skipped < chosen
                && chosen < fallback
                && fallback < focus,
            "{script}"
        );
        assert!(!script.contains("control.focus(); return;"), "{script}");
        assert!(
            script.contains("input[type=radio]:not([disabled])"),
            "{script}"
        );
        assert!(script.starts_with("requestAnimationFrame(() => requestAnimationFrame("));
    }

    #[test]
    fn a_group_focus_skips_disabled_inputs_and_falls_back_to_the_group() {
        let script = focus_field_script("sharing-summary-turns");
        assert!(
            script.contains("getElementById('sharing-summary-turns')"),
            "{script}"
        );
        // The first input that can take the focus, never a disabled one.
        assert!(
            script.contains("field.querySelector('input:not([disabled])')"),
            "{script}"
        );
        // With none, the group itself.
        assert!(script.contains("?? field)"), "{script}");
        // A field that is itself the control takes it.
        assert!(
            script.contains("field.matches('input, select, textarea') ? field"),
            "{script}"
        );
    }

    #[test]
    fn a_scheduled_focus_does_nothing_once_its_scope_was_cancelled() {
        let script = focus_when_shown_script("heading-1", "scope-9");
        let remembers = script
            .find("const epoch = (scopes['scope-9'] ??= 0)")
            .expect("the epoch is taken when scheduled");
        let frames = script
            .find("requestAnimationFrame")
            .expect("the lookup is scheduled");
        let checks = script
            .find("if (scopes['scope-9'] !== epoch)")
            .expect("the callback compares the epoch");
        let looks = script
            .find("getElementById('heading-1')")
            .expect("the lookup");
        let focuses = script.find("element.focus()").expect("the focus");
        // The epoch is taken before the frames; the callback compares it
        // before it looks anything up, so a cancelled scope never focuses.
        assert!(
            remembers < frames && frames < checks && checks < looks && looks < focuses,
            "{script}"
        );
        // Another scope is not cancelled by this one.
        assert!(!script.contains("scope-8"), "{script}");
        // Cancelling removes the scope the callback compares with.
        let cancel = cancel_focus_script("scope-9");
        assert!(
            cancel.contains("delete window.__ideapotFocusScopes?.['scope-9']"),
            "{cancel}"
        );
    }

    #[test]
    fn a_scheduled_focus_gives_up_after_something_the_person_did() {
        let script = focus_element_script("check-understanding-answer-1");
        let frames = script.find("requestAnimationFrame").unwrap();
        // The count of the person's actions is taken when asked, before the frames.
        let takes = script
            .find("const actions = window.__ideapotActions;")
            .unwrap();
        assert!(takes < frames, "{script}");
        // Pointer presses, typing, clicks and key presses (not auto-repeats) are counted.
        for listener in [
            "addEventListener('pointerdown', act, true)",
            "addEventListener('input', act, true)",
            "addEventListener('click', act, true)",
            "addEventListener('keydown', event => { if (!event.repeat) act(); }, true)",
        ] {
            assert!(script.contains(listener), "{listener}: {script}");
        }
        // The callback compares it after the handoff check and before it focuses.
        let handoff = script.find("!== handoff").unwrap();
        let compares = script.find("window.__ideapotActions !== actions").unwrap();
        let focus = script.find(".focus()").unwrap();
        assert!(
            frames < handoff && handoff < compares && compares < focus,
            "{script}"
        );
        // Where the focus is does not decide.
        assert!(!script.contains("activeElement"), "{script}");
    }

    #[test]
    fn an_explicit_handoff_ends_the_focus_requests_made_before_it() {
        let bump = "window.__ideapotFocusHandoff = (window.__ideapotFocusHandoff ?? 0) + 1;";
        let take = "const handoff = (window.__ideapotFocusHandoff ?? 0);";
        // The handoff bumps the count before its own frames, and takes none
        // to compare: its own focus is never dropped.
        let handoff = focus_element_in_view_script("work-mode-switch");
        let frames = handoff.find("requestAnimationFrame").unwrap();
        assert!(handoff.find(bump).unwrap() < frames, "{handoff}");
        assert!(!handoff.contains("const handoff"), "{handoff}");
        // A request takes the count when asked and compares it before it
        // looks anything up or focuses: one asked before a bump differs and
        // ends, one asked after a bump takes the new count and focuses.
        for script in [
            focus_when_shown_script("check-7", "scope-1"),
            focus_element_script("work-mode-stay"),
        ] {
            let takes = script.find(take).expect("takes the count");
            let frames = script.find("requestAnimationFrame").unwrap();
            let checks = script
                .find("if ((window.__ideapotFocusHandoff ?? 0) !== handoff)")
                .expect("compares the count");
            let focus = script.find(".focus()").unwrap();
            assert!(
                takes < frames && frames < checks && checks < focus,
                "{script}"
            );
            assert!(!script.contains(bump), "{script}");
        }
        // A landing superseded by a handoff ends its wait (true) instead of
        // being retried into a later focus theft.
        let landing = focus_when_shown_script("check-7", "scope-1");
        let checks = landing.find("!== handoff").unwrap();
        assert!(
            landing[checks..].starts_with("!== handoff) { dioxus.send(true); return; }"),
            "{landing}"
        );
    }

    #[derive(Clone, Copy)]
    struct ScopeProbe {
        shown: Signal<bool>,
        held: Signal<Option<String>>,
    }

    #[component]
    fn ScopeHolder() -> Element {
        let scope = use_focus_scope();
        let probe = use_context::<ScopeProbe>();
        use_hook(|| {
            let mut held = probe.held;
            held.set(Some(scope.0.clone()));
        });
        rsx! { p { "here" } }
    }

    #[component]
    fn ScopeHarness() -> Element {
        let probe = use_context::<ScopeProbe>();
        rsx! {
            if (probe.shown)() {
                ScopeHolder {}
            } else {
                p { "elsewhere" }
            }
        }
    }

    #[test]
    fn a_component_cancels_its_focus_scope_when_it_goes() {
        CANCELLED_FOCUS_SCOPES.with(|cancelled| cancelled.borrow_mut().clear());
        let mut dom = VirtualDom::new(ScopeHarness);
        let probe = dom.in_scope(ScopeId::ROOT, || ScopeProbe {
            shown: Signal::new(true),
            held: Signal::new(None),
        });
        dom.provide_root_context(probe);
        dom.rebuild_in_place();
        let scope = dom
            .in_runtime(|| (probe.held)())
            .expect("the component made a scope");
        // Positive control: while it is here nothing is cancelled.
        assert!(CANCELLED_FOCUS_SCOPES.with(|cancelled| cancelled.borrow().is_empty()));
        dom.in_runtime(|| {
            let mut shown = probe.shown;
            shown.set(false);
        });
        dom.render_immediate(&mut dioxus::dioxus_core::NoOpMutations);
        assert_eq!(
            CANCELLED_FOCUS_SCOPES.with(|cancelled| cancelled.borrow().clone()),
            vec![scope]
        );
    }

    #[test]
    fn a_target_hidden_by_the_simple_view_does_not_switch_the_content_view() {
        for script in [
            scroll_into_view_script("a-form"),
            crate::machine_text::JS_LOCATION_HASH_SCRIPT.to_owned(),
            crate::machine_text::JS_REVEAL_SCRIPT.to_owned(),
        ] {
            let guard = script
                .find("closest('[data-work-mode-hidden]')")
                .expect("mode guard");
            let reveal = script
                .find("getElementById('view-exploration')")
                .expect("view reveal");
            assert!(guard < reveal, "{script}");
            assert!(script[guard..reveal].contains("return;"), "{script}");
        }
    }

    #[test]
    fn the_work_mode_cookie_has_the_browser_contract_attributes() {
        for mode in [
            crate::work_mode::WorkMode::Full,
            crate::work_mode::WorkMode::Simple,
        ] {
            let script = remember_work_mode_script(mode);
            for token in [
                "ip_work_mode=",
                mode.tag(),
                "Path=/",
                "Max-Age=31536000",
                "SameSite=Lax",
                "location.protocol === 'https:' ? '; Secure'",
            ] {
                assert!(script.contains(token), "{script}");
            }
            assert!(!script.contains("HttpOnly"), "{script}");
        }
    }
}
