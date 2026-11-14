//! Bringing a section of a screen into view once the screen has drawn it.

use dioxus::prelude::*;

/// Scrolls the element with `id` into view as soon as it is shown (polled for
/// about two seconds). The router's history push does not scroll to a fragment
/// the way a document navigation does, and a screen draws its sections after its
/// read completes. A record inside the official view's hidden exploration
/// content is an explicit request to see it: the exploration view is chosen
/// (once) and the choice stays until the reader picks the official view again.
pub(crate) fn scroll_into_view_when_drawn(id: &str) {
    let _ = document::eval(&format!(
        "let tries = 0; let revealed = false; const timer = setInterval(() => {{ const section = document.getElementById('{id}'); if (section && section.closest('[hidden]')) {{ if (!revealed) {{ revealed = true; document.getElementById('view-exploration')?.click(); }} if (++tries > 40) {{ clearInterval(timer); }} }} else if (section) {{ section.scrollIntoView(); clearInterval(timer); }} else if (++tries > 40) {{ clearInterval(timer); }} }}, 50);"
    ));
}

/// Scrolls to the element the address's fragment names, as soon as it is
/// shown. A document load or a router move to an address with a fragment lands
/// on a screen that draws its records after its read, so the browser's own
/// jump finds nothing. A target inside hidden content (the official view)
/// chooses the exploration view first, as `scroll_into_view_when_drawn` does.
pub(crate) fn scroll_to_location_hash_when_drawn() {
    let _ = document::eval(
        "const id = decodeURIComponent(location.hash.slice(1)); if (id) { let tries = 0; let revealed = false; const timer = setInterval(() => { const target = document.getElementById(id); if (target && target.closest('[hidden]')) { if (!revealed) { revealed = true; document.getElementById('view-exploration')?.click(); } if (++tries > 40) { clearInterval(timer); } } else if (target) { target.scrollIntoView(); clearInterval(timer); } else if (++tries > 40) { clearInterval(timer); } }, 50); }",
    );
}

/// Whether the element is shown: no ancestor (or the element) carries the
/// `hidden` attribute, which is how the official view keeps exploration
/// content mounted.
#[cfg(feature = "web")]
pub(crate) fn is_shown(element: &web_sys::Element) -> bool {
    element.closest("[hidden]").ok().flatten().is_none()
}

/// Focuses the first field (text field, input or choice) inside the element
/// `container_id` once the renderer has shown it (a hidden element cannot take
/// focus). Of a group of radios the chosen one is the field: it is the one
/// tab stop of the group.
pub(crate) fn focus_first_field_when_shown(container_id: &str) {
    let _ = document::eval(&format!(
        "requestAnimationFrame(() => requestAnimationFrame(() => document.querySelector('#{container_id} textarea, #{container_id} input:not([type=radio]), #{container_id} input[type=radio]:checked, #{container_id} select')?.focus()));"
    ));
}

/// Focuses the form control `id` once the renderer has drawn its error state
/// (two animation frames later): the control itself, or for a group its first
/// input, or the group itself when it has none (an empty group takes the
/// focus programmatically).
pub(crate) fn focus_field_when_drawn(id: &str) {
    let _ = document::eval(&format!(
        "requestAnimationFrame(() => requestAnimationFrame(() => {{ const field = document.getElementById('{id}'); const target = field && (field.matches('input, select, textarea') ? field : (field.querySelector('input') ?? field)); target?.focus(); }}));"
    ));
}

/// The script that focuses the element `id` after two animation frames: it
/// opens every `details` that holds the element first (a record a collapsed
/// history holds is a record the focus must still reach), and says whether
/// the focus landed. An element that is missing or has a `hidden` ancestor
/// is left for a later try.
fn focus_when_shown_script(id: &str) -> String {
    format!(
        "requestAnimationFrame(() => requestAnimationFrame(() => {{ const element = document.getElementById('{id}'); if (!element || element.closest('[hidden]')) {{ dioxus.send(false); return; }} for (let d = element.closest('details'); d; d = d.parentElement && d.parentElement.closest('details')) d.open = true; element.focus(); dioxus.send(document.activeElement === element); }}));"
    )
}

/// Focuses the element `id` when it is shown (see [`focus_when_shown_script`])
/// and says whether the focus landed.
pub(crate) async fn focus_element_when_shown(id: &str) -> bool {
    let mut eval = document::eval(&focus_when_shown_script(id));
    eval.recv::<bool>().await.unwrap_or(false)
}

/// Focuses the element `id` once the renderer has settled.
pub(crate) fn focus_element_when_settled(id: &str) {
    let _ = document::eval(&format!(
        "requestAnimationFrame(() => requestAnimationFrame(() => document.getElementById('{id}')?.focus()));"
    ));
}

/// Makes the address fragment open the evidence disclosure (`relied-evidence`)
/// and every disclosure inside it that holds the record (the other claims of
/// the decision screen), when it names a claim or an objection inside it, now and on every later
/// `hashchange`, then scrolls to the record once it exists. The handler is
/// bound once per document; each call re-points it at the current screen.
pub(crate) fn reveal_fragment_in_relied_evidence() {
    let _ = document::eval(
        "window.__ipReveal = (explicit) => { const id = explicit || decodeURIComponent(location.hash.slice(1)); if (!(id.startsWith('claim-') || id.startsWith('objection-'))) return; const details = document.getElementById('relied-evidence'); if (!details) return; if (details.closest('[hidden]')) { document.getElementById('view-exploration')?.click(); } details.open = true; let tries = 0; const timer = setInterval(() => { const target = document.getElementById(id); if (target) { for (let d = target.closest('details'); d; d = d.parentElement && d.parentElement.closest('details')) d.open = true; } if (target && target.getClientRects().length > 0) { target.scrollIntoView(); clearInterval(timer); } else if (++tries > 40) { clearInterval(timer); } }, 50); }; if (!window.__ipRevealBound) { window.__ipRevealBound = true; window.addEventListener('hashchange', () => window.__ipReveal && window.__ipReveal()); } window.__ipReveal();",
    );
}

/// Opens the evidence disclosure for the record `id` and scrolls to it.
pub(crate) fn reveal_record_in_relied_evidence(id: &str) {
    let _ = document::eval(&format!("window.__ipReveal && window.__ipReveal('{id}');"));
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
        let script = focus_when_shown_script("check-7");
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
}
