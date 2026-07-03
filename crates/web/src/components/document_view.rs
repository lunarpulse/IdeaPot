use dioxus::prelude::*;

/// Snapshot of a text selection inside one document anchor block.
#[derive(Clone, Debug, PartialEq)]
pub struct SelectionInfo {
    pub anchor_id: String,
    pub exact: String,
    pub prefix: String,
    pub suffix: String,
    pub start: u32,
    pub end: u32,
}

/// Shared comment-selection state surfaced by the workspace `Shell` and
/// consumed by `DocumentView`, `CommentThread`, and `CommentComposer`.
#[derive(Clone, Copy)]
pub struct CommentSelection {
    pub selection: Signal<Option<SelectionInfo>>,
    pub focused_anchor: Signal<Option<String>>,
    pub composer_open: Signal<bool>,
    pub reload_comments: Signal<u64>,
}

#[derive(Props, PartialEq, Clone)]
pub struct DocumentViewProps {
    #[props(default)]
    pub html: String,
    #[props(default)]
    pub title: String,
    #[props(default)]
    pub version: u32,
    #[props(default)]
    pub anchor_ids: Vec<String>,
}

#[component]
pub fn DocumentView(props: DocumentViewProps) -> Element {
    let display_title = if props.title.is_empty() {
        "Untitled"
    } else {
        &props.title
    };
    let aria_label = format!("Document: {display_title} — version {}", props.version);
    let anchor_ids_value = props.anchor_ids.join(",");

    #[cfg(feature = "web")]
    {
        let fallback_selection = use_signal(|| None::<SelectionInfo>);
        let fallback_focused = use_signal(|| None::<String>);
        let fallback_open = use_signal(|| false);
        let fallback_reload = use_signal(|| 0u64);
        let ctx = try_use_context::<CommentSelection>().unwrap_or(CommentSelection {
            selection: fallback_selection,
            focused_anchor: fallback_focused,
            composer_open: fallback_open,
            reload_comments: fallback_reload,
        });
        // Review fix (Story 1.9): `setup_selection_listener` and
        // `update_anchor_highlight` register DOM listeners/effects. Calling
        // them unconditionally in the render body re-ran on every re-render
        // of `DocumentView` (e.g. when `props.version`/`props.html` change on a
        // re-import), adding a new duplicate `selectionchange` listener each
        // time. Only the first render's listener was ever detached by the
        // inner `use_drop`, so subsequent listeners leaked. Wrapping both
        // setup calls in `use_hook` runs them exactly once per mount.
        // `update_anchor_highlight`'s inner `use_effect` remains reactive to
        // `focused_anchor` signal changes.
        use_hook(|| {
            setup_selection_listener(ctx.selection);
            update_anchor_highlight(ctx.focused_anchor);
        });
    }

    rsx! {
        article {
            class: "mx-auto w-full",
            style: "max-width: var(--reading-measure)",
            aria_label: "{aria_label}",
            "data-anchor-ids": "{anchor_ids_value}",
            h1 {
                tabindex: "-1",
                autofocus: true,
                class: "text-doc-h2 text-ink",
                "{display_title}"
            }
            p { class: "mt-1 text-ui-meta text-ink-faint",
                "Version {props.version}"
            }
            div {
                class: "document-body mt-4 text-doc-body text-doc-ink",
                dangerous_inner_html: "{props.html}"
            }
        }
    }
}

#[cfg(feature = "web")]
fn setup_selection_listener(mut selection: Signal<Option<SelectionInfo>>) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::prelude::*;
    use wasm_bindgen::JsCast;

    type ListenerHandle =
        Rc<RefCell<Option<(Closure<dyn FnMut(web_sys::Event)>, web_sys::Window)>>>;
    let stored: ListenerHandle = Rc::new(RefCell::new(None));

    let closure = Closure::wrap(Box::new(move |_ev: web_sys::Event| {
        if let Some(info) = capture_selection_info() {
            selection.set(Some(info));
        } else {
            selection.set(None);
        }
    }) as Box<dyn FnMut(_)>);

    let Some(window) = web_sys::window() else {
        return;
    };
    let _ = window
        .add_event_listener_with_callback("selectionchange", closure.as_ref().unchecked_ref());
    *stored.borrow_mut() = Some((closure, window.clone()));

    use_drop({
        let stored = stored.clone();
        move || {
            if let Some((closure, window)) = stored.borrow_mut().take() {
                let _ = window.remove_event_listener_with_callback(
                    "selectionchange",
                    closure.as_ref().unchecked_ref(),
                );
            }
        }
    });
}

#[cfg(feature = "web")]
fn capture_selection_info() -> Option<SelectionInfo> {
    const SHOW_TEXT: u32 = 4;

    let window = web_sys::window()?;
    let document = window.document()?;
    let selection = document.get_selection().ok()??;

    if selection.range_count() == 0 {
        return None;
    }

    let range = selection.get_range_at(0).ok()?;
    let exact: String = selection.to_string().into();
    if exact.is_empty() {
        return None;
    }

    let start_container = range.start_container().ok()?;
    let end_container = range.end_container().ok()?;

    let start_anchor = closest_anchor(&start_container)?;
    let end_anchor = closest_anchor(&end_container)?;

    // Cross-block selections are not valid anchors: the start and end
    // boundary points must live inside the same [data-anchor-id] block.
    if start_anchor != end_anchor {
        return None;
    }

    let anchor = start_anchor;
    if anchor.closest("article").ok().flatten().is_none() {
        return None;
    }

    let anchor_id = anchor.get_attribute("data-anchor-id")?;
    let full_text = anchor.text_content().unwrap_or_default();

    let start_char = offset_within_anchor(
        &document,
        &anchor,
        &start_container,
        range.start_offset().ok()? as i32,
        SHOW_TEXT,
    )?;
    let end_char = offset_within_anchor(
        &document,
        &anchor,
        &end_container,
        range.end_offset().ok()? as i32,
        SHOW_TEXT,
    )?;

    let prefix = full_text
        .chars()
        .take(start_char as usize)
        .collect::<String>()
        .chars()
        .rev()
        .take(32)
        .collect::<String>()
        .chars()
        .rev()
        .collect();
    let suffix = full_text
        .chars()
        .skip(end_char as usize)
        .take(32)
        .collect();

    Some(SelectionInfo {
        anchor_id,
        exact,
        prefix,
        suffix,
        start: start_char,
        end: end_char,
    })
}

#[cfg(feature = "web")]
fn closest_anchor(node: &web_sys::Node) -> Option<web_sys::Element> {
    use wasm_bindgen::JsCast;

    let element = match node.clone().dyn_into::<web_sys::Element>() {
        Ok(el) => el,
        Err(node) => {
            let parent = node.parent_node()?;
            parent.dyn_into::<web_sys::Element>().ok()?
        }
    };
    element.closest("[data-anchor-id]").ok().flatten()
}

/// Convert a DOM boundary point (container + offset) to a character offset
/// within the anchor block, counting Rust `char`s (Unicode scalar points)
/// from the anchor's first text node. Walks the anchor's text descendants in
/// document order using a TreeWalker so repeated text does not mis-position
/// the selection (Story 1.9 review fix).
#[cfg(feature = "web")]
fn offset_within_anchor(
    document: &web_sys::Document,
    anchor: &web_sys::Element,
    target_container: &web_sys::Node,
    target_offset: i32,
    show_text: u32,
) -> Option<u32> {
    let walker = document
        .create_tree_walker_with_what_to_show(anchor, show_text)
        .ok()?;
    let mut char_count = 0u32;
    let mut node = walker.next_node().ok().flatten();
    while let Some(text_node) = node {
        if text_node == *target_container {
            let text = text_node.text_content().unwrap_or_default();
            let offset_in_chars = utf16_offset_to_char_count(&text, target_offset)?;
            return Some(char_count + offset_in_chars as u32);
        }
        let text = text_node.text_content().unwrap_or_default();
        char_count += text.chars().count() as u32;
        node = walker.next_node().ok().flatten();
    }
    None
}

/// Convert a DOM UTF-16 offset to a Rust `char` count. DOM text offsets are
/// UTF-16 code units; the rest of the application counts Unicode scalar
/// points, so this maps between the two encodings.
#[cfg(feature = "web")]
fn utf16_offset_to_char_count(text: &str, utf16_offset: i32) -> Option<usize> {
    if utf16_offset < 0 {
        return None;
    }
    let mut utf16_count = 0usize;
    let mut char_count = 0usize;
    for c in text.chars() {
        if utf16_count >= utf16_offset as usize {
            return Some(char_count);
        }
        utf16_count += c.encode_utf16(&mut [0; 2]).len();
        char_count += 1;
    }
    if utf16_count >= utf16_offset as usize {
        Some(char_count)
    } else {
        None
    }
}

#[cfg(feature = "web")]
fn update_anchor_highlight(focused_anchor: Signal<Option<String>>) {
    use std::cell::RefCell;
    use std::rc::Rc;
    use wasm_bindgen::JsCast;

    let prev: Rc<RefCell<Option<String>>> = Rc::new(RefCell::new(None));

    use_effect({
        let prev = prev.clone();
        move || {
            let current = focused_anchor().clone();
            let window = web_sys::window();
            let _document = window.as_ref().and_then(|w| w.document());

            let clear = |id: &str| {
                let document = web_sys::window()?.document()?;
                let selector = format!("[data-anchor-id=\"{id}\"]");
                let el = document.query_selector(&selector).ok().flatten()?;
                let el = el.dyn_into::<web_sys::Element>().ok()?;
                let _ = el.class_list().remove_1("comment-anchor-highlight");
                Some(())
            };

            let apply = |id: &str| {
                let document = web_sys::window()?.document()?;
                let selector = format!("[data-anchor-id=\"{id}\"]");
                let el = document.query_selector(&selector).ok().flatten()?;
                let el = el.dyn_into::<web_sys::Element>().ok()?;
                let _ = el.class_list().add_1("comment-anchor-highlight");
                Some(())
            };

            if let Some(prev_id) = &*prev.borrow() {
                let _ = clear(prev_id);
            }
            if let Some(current_id) = &current {
                let _ = apply(current_id);
            }

            *prev.borrow_mut() = current;
        }
    });
}
