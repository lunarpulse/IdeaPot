//! The lifetime of a success sentence that tells a member their own record
//! was made, where the frame (not the screen that draws it) owns the state.
//! The sentence ends when the member changes something on that surface, when
//! they leave the screen and come back, and, for a receipt that belongs to a
//! topic version, when the topic moves past it. A sentence confirmed while
//! the screen was away is never drawn on return.
//!
//! These hooks hold no sentence and draw nothing: a failure, an unconfirmed
//! result and its resend control, a blocked reason, a retained draft and a
//! copy or export result are not success and keep their own lifetime.

use dioxus::prelude::*;

use crate::context_header::TopicContext;

/// Whether the private panel is open (`true` where the screen has no panel
/// context). A panel is hidden while closed, never unmounted, so for what is
/// drawn inside it a closed panel is the screen left.
pub(crate) fn use_panel_open() -> bool {
    try_use_context::<TopicContext>().is_none_or(|context| (context.assistant)())
}

/// Says in `shown` whether the screen that draws a success sentence is here
/// (`here`, and mounted), and calls `left` when it is left: the screen is
/// closed or unmounted. `left` clears the frame's sentence; an answer that
/// arrives while `shown` is `false` is told no sentence.
pub(crate) fn use_presence(shown: Signal<bool>, here: bool, left: impl Fn() + Copy + 'static) {
    use_effect(use_reactive!(|here| {
        let mut shown = shown;
        if let Ok(mut shown) = shown.try_write() {
            *shown = here;
        }
        if !here {
            left();
        }
    }));
    use_drop(move || {
        let mut shown = shown;
        if let Ok(mut shown) = shown.try_write() {
            *shown = false;
        }
        left();
    });
}

/// The sentence of a receipt that belongs to a topic version: `said` while the
/// topic the header shows has not moved past the version it was first drawn
/// at, `None` after. A different receipt takes the version it is first drawn
/// at itself; the header showing no version never ends one.
pub(crate) fn use_until_moved<T>(said: Option<T>) -> Option<T>
where
    T: Clone + PartialEq + 'static,
{
    let now = try_use_context::<TopicContext>()
        .and_then(|context| (context.facts)().map(|facts| facts.topic_version));
    let mut seen = use_signal(|| None::<(T, u64)>);
    use_effect(use_reactive!(|said, now| {
        match said {
            None => {
                if seen.peek().is_some() {
                    seen.set(None);
                }
            }
            Some(said) => {
                if let Some(now) = now {
                    let held = seen.peek().as_ref().map(|(held, _)| held == &said);
                    if held != Some(true) {
                        seen.set(Some((said, now)));
                    }
                }
            }
        }
    }));
    let moved = matches!(
        (&*seen.read(), &said, now),
        (Some((held, at)), Some(said), Some(now)) if held == said && now > *at
    );
    said.filter(|_| !moved)
}
