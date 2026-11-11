// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Exporting the previewed bundle: the export request is exactly the request
//! the shown preview was made with plus its `bundle_sha256`, under one fresh
//! command id per attempt. The server judges it again and records it only
//! when it rebuilds exactly those bytes; the answer carries the exported
//! bytes, which the member downloads or copies in the browser. Neither is
//! recorded: exported is not delivered.
use super::attempt::{command_failure, known_text, Attempt, CommandFailure, ReadState, Settled};
use super::redelivery::redelivery_message;
use super::{Shown, SERVER_TEXTS};
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::delivery::*;

pub(super) const EXPORT_NOTICE: &str = "Exporting records the target, purpose, items and SHA-256 of this bundle for every topic member to see. IdeaPot never sends it anywhere; you give it to the recipient yourself.";
pub(super) const EXPORT: &str = "Export bundle";
pub(super) const EXPORTING: &str = "Exporting…";
pub(super) const PREVIEW_FIRST: &str = "Preview the bundle before exporting.";
pub(super) const CONFIRM_AND_PREVIEW: &str =
    "Confirm every chosen item and preview again before exporting.";
pub(super) const EXPORTED: &str = "Exported";
pub(super) const DOWNLOAD: &str = "Download JSON";
pub(super) const COPY: &str = "Copy JSON";
pub(super) const COPIED: &str = "Copied.";
/// When the Clipboard API fails and the JSON could not be selected either
/// (not a plan sentence: the plan's wording claims a selection).
pub(super) const COPY_FAILED_UNSELECTED: &str =
    "Copy failed. Select the JSON and copy it with your keyboard.";
pub(super) const COPY_FAILED: &str =
    "Copy failed. The JSON is selected; copy it with your keyboard.";
pub(super) const NOT_DELIVERED: &str =
    "Exported is not delivered. After you give this file to the recipient, record the delivery below.";
pub(super) const BUNDLE_CHANGED: &str =
    "Not exported: the bundle changed since your preview. Preview again before exporting.";
pub(super) const NOT_ALL_INCLUDED: &str =
    "Not exported: some chosen items can no longer be included. Preview again to see why.";
pub(super) const EXPORT_CONFLICT: &str =
    "Not exported: the topic changed while exporting. Preview again.";
pub(super) const CONFIRM_EVERY_ITEM: &str =
    "Confirm external sharing of every chosen item before exporting.";
pub(super) const PREVIEW_AGAIN: &str = "Preview the bundle again before exporting.";
pub(super) const EXPORT_UNKNOWN: &str = "The export may or may not have been recorded.";
pub(super) const RETRY_EXPORT: &str = "Retry export";

/// The export's own refusals; the target, purpose and item refusals are the
/// preview's ([`SERVER_TEXTS`]).
pub(super) const EXPORT_TEXTS: [&str; 4] = [
    PREVIEW_AGAIN,
    CONFIRM_EVERY_ITEM,
    NOT_ALL_INCLUDED,
    BUNDLE_CHANGED,
];

pub(super) fn exported_line(export: u64, sha: &str) -> String {
    format!("Exported as export {export}. Bundle SHA-256: {sha}")
}

/// A retry of an earlier export whose bytes today's topic no longer builds.
pub(super) fn recorded_line(export: u64) -> String {
    format!("Recorded as export {export} earlier. The topic has changed since, so the bundle is not shown again. Preview again to export the current version.")
}

pub(super) fn download_name(export: u64) -> String {
    format!("ideapot-handoff-export-{export}.json")
}

/// The digest to export, or why the shown preview cannot be exported.
pub(super) fn export_gate(preview: Option<&HandoffPreviewWire>) -> Result<&str, &'static str> {
    let preview = preview.ok_or(PREVIEW_FIRST)?;
    if !preview.exportable {
        return Err(CONFIRM_AND_PREVIEW);
    }
    preview.bundle_sha256.as_deref().ok_or(CONFIRM_AND_PREVIEW)
}

/// Exactly the request the preview was made with, its digest and the
/// attempt's command id.
pub(super) fn export_request(
    preview: &HandoffPreviewRequestWire,
    bundle_sha256: &str,
    command_id: Uuid,
) -> HandoffExportRequestWire {
    HandoffExportRequestWire {
        topic_id: preview.topic_id,
        command_id,
        target: preview.target.clone(),
        purpose: preview.purpose.clone(),
        items: preview.items.clone(),
        bundle_sha256: bundle_sha256.to_owned(),
        redelivers: preview.redelivers,
    }
}

pub(super) fn export_failure(error: &ServerFnError) -> CommandFailure {
    if let ServerFnError::ServerError { message, .. } = error {
        if let Some(text) = redelivery_message(message) {
            return CommandFailure::Told(text);
        }
    }
    command_failure(error, EXPORT_CONFLICT, |message| {
        known_text(&EXPORT_TEXTS, message).or_else(|| known_text(&SERVER_TEXTS, message))
    })
}

/// The last definite answer to an export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum ExportOutcome {
    /// The exported bytes, exactly as the server returned them.
    Exported {
        export: u64,
        bundle_sha256: String,
        bundle_json: String,
    },
    /// A retry found the export recorded earlier, without its bytes.
    Recorded {
        export: u64,
    },
    Refused(&'static str),
    /// A refusal of a re-delivery, in the server's sentence (it names an
    /// export number).
    Declined(String),
}

/// The export command of the screen, owned by the route component.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct ExportState {
    pub(super) attempt: Attempt<HandoffExportRequestWire>,
    pub(super) outcome: Option<ExportOutcome>,
}

impl ExportState {
    /// A new export of the shown preview, or `None` when one is in flight or
    /// unconfirmed, or when the preview cannot be exported (its guidance
    /// becomes the outcome).
    pub(super) fn start(
        &mut self,
        shown: Option<&Shown>,
    ) -> Option<(HandoffExportRequestWire, u64)> {
        if self.attempt.busy() {
            return None;
        }
        let shown = match shown {
            Some(shown) => shown,
            None => {
                self.outcome = Some(ExportOutcome::Refused(PREVIEW_FIRST));
                return None;
            }
        };
        let sha = match export_gate(Some(&shown.preview)) {
            Ok(sha) => sha,
            Err(text) => {
                self.outcome = Some(ExportOutcome::Refused(text));
                return None;
            }
        };
        self.outcome = None;
        self.attempt
            .start(|command_id| export_request(&shown.request, sha, command_id))
    }

    /// The exact retained request, to confirm an unknown outcome.
    pub(super) fn recover(&mut self) -> Option<(HandoffExportRequestWire, u64)> {
        self.attempt.recover()
    }

    pub(super) fn settle(
        &mut self,
        generation: u64,
        result: Result<HandoffExportReceiptWire, ServerFnError>,
    ) -> Settled {
        let failure = result.as_ref().err().map(export_failure);
        if !self.attempt.settle(generation, failure.as_ref()) {
            return Settled::Ignored;
        }
        match (result, failure) {
            (Ok(receipt), _) => {
                self.outcome = Some(match receipt.bundle_json {
                    Some(bundle_json) => ExportOutcome::Exported {
                        export: receipt.export,
                        bundle_sha256: receipt.bundle_sha256,
                        bundle_json,
                    },
                    None => ExportOutcome::Recorded {
                        export: receipt.export,
                    },
                });
                Settled::Definite { refresh: true }
            }
            (Err(_), Some(CommandFailure::Refused(text))) => {
                self.outcome = Some(ExportOutcome::Refused(text));
                Settled::Definite { refresh: false }
            }
            (Err(_), Some(CommandFailure::Told(text))) => {
                self.outcome = Some(ExportOutcome::Declined(text));
                Settled::Definite { refresh: false }
            }
            (Err(_), Some(CommandFailure::Lost)) => {
                self.outcome = None;
                Settled::Lost
            }
            (Err(_), _) => Settled::Unknown,
        }
    }

    /// The exported bytes are on screen.
    pub(super) fn shows_bytes(&self) -> bool {
        matches!(self.outcome, Some(ExportOutcome::Exported { .. }))
    }

    /// The bytes are shown only right after the answer: a change that can
    /// alter what was judged (a `HANDOFF_KINDS` change of this topic, or an
    /// explicit reload) replaces them with the record's number alone. The
    /// retained request and the record stay.
    pub(super) fn topic_changed(&mut self) {
        if let Some(ExportOutcome::Exported { export, .. }) = self.outcome {
            self.outcome = Some(ExportOutcome::Recorded { export });
        }
    }

    /// Whether a read in state `read` changes anything here.
    pub(super) fn affected_by(&self, read: ReadState) -> bool {
        match read {
            ReadState::Loading | ReadState::Ready => false,
            ReadState::Failed => self.shows_bytes(),
            ReadState::Denied => !self.attempt.is_clear() || self.outcome.is_some(),
        }
    }

    /// A read never touches the retained request, except that lost access
    /// drops it. A failed read leaves only the record's number of the
    /// exported bytes, and a denied read removes everything: nothing
    /// protected stays on screen as if current.
    pub(super) fn after_read(&mut self, read: ReadState) {
        match read {
            ReadState::Loading | ReadState::Ready => {}
            ReadState::Failed => self.topic_changed(),
            ReadState::Denied => {
                self.attempt.forget();
                self.outcome = None;
            }
        }
    }
}

/// Under the shown preview: the notice and the export button, disabled with
/// its guidance when the preview cannot be exported.
#[component]
pub(super) fn ExportArea(
    guidance: Option<&'static str>,
    pending: bool,
    blocked: bool,
    onexport: EventHandler<()>,
) -> Element {
    let described = if guidance.is_some() {
        "handoff-export-notice handoff-export-guidance"
    } else {
        "handoff-export-notice"
    };
    rsx! {
        div { id: "handoff-export", class: "mt-6",
            p { id: "handoff-export-notice", "{EXPORT_NOTICE}" }
            button { id: "handoff-export-button", r#type: "button", class: "mt-2 rounded border border-rule px-4 py-3",
                disabled: pending || blocked || guidance.is_some(),
                "aria-describedby": "{described}",
                onclick: move |_| onexport.call(()),
                if pending { "{EXPORTING}" } else { "{EXPORT}" }
            }
            if let Some(text) = guidance {
                p { id: "handoff-export-guidance", class: "mt-2", "{text}" }
            }
        }
    }
}

/// The last definite answer to an export. `delivered` says that the records
/// now hold a delivery statement for the export shown.
#[component]
pub(super) fn ExportOutcomeView(outcome: ExportOutcome, delivered: bool) -> Element {
    match outcome {
        ExportOutcome::Exported {
            export,
            bundle_sha256,
            bundle_json,
        } => rsx! {
            for export in [export] {
                ExportResult { key: "{export}", export, bundle_sha256: bundle_sha256.clone(), bundle_json: bundle_json.clone(), delivered }
            }
        },
        ExportOutcome::Recorded { export } => rsx! {
            section { id: "handoff-export-result", class: "mt-6", "aria-labelledby": "handoff-export-heading",
                h2 { id: "handoff-export-heading", class: "text-heading", "{EXPORTED}" }
                p { id: "handoff-export-summary", role: "status", "{recorded_line(export)}" }
            }
        },
        ExportOutcome::Refused(text) => rsx! {
            p { id: "handoff-export-error", role: "alert", class: "mt-4", "{text}" }
        },
        ExportOutcome::Declined(text) => rsx! {
            p { id: "handoff-export-error", role: "alert", class: "mt-4", "{text}" }
        },
    }
}

/// What a copy attempt says.
pub(super) fn copy_status(copied: bool, selected: bool) -> &'static str {
    match (copied, selected) {
        (true, _) => COPIED,
        (false, true) => COPY_FAILED,
        (false, false) => COPY_FAILED_UNSELECTED,
    }
}

/// The exported bytes with their number and digest; downloading or copying
/// them happens in the browser and is recorded nowhere. "Exported is not
/// delivered" goes once a delivery statement for it is recorded.
#[component]
fn ExportResult(
    export: u64,
    bundle_sha256: String,
    bundle_json: String,
    delivered: bool,
) -> Element {
    let mut status = use_signal(|| None::<&'static str>);
    let download = bundle_json.clone();
    let copy = bundle_json.clone();
    rsx! {
        section { id: "handoff-export-result", class: "mt-6", "aria-labelledby": "handoff-export-heading",
            h2 { id: "handoff-export-heading", class: "text-heading", "{EXPORTED}" }
            p { id: "handoff-export-summary", role: "status", "{exported_line(export, &bundle_sha256)}" }
            div { class: "mt-2 flex gap-2",
                button { id: "handoff-export-download", r#type: "button", class: "rounded border border-rule px-4 py-3",
                    onclick: move |_| download_json(&download, &download_name(export)),
                    "{DOWNLOAD}"
                }
                button { id: "handoff-export-copy", r#type: "button", class: "rounded border border-rule px-4 py-3",
                    onclick: move |_| {
                        let copied = copy_json(&copy);
                        spawn(async move {
                            let copied = copied.await;
                            let selected = !copied && select_export_json();
                            status.set(Some(copy_status(copied, selected)));
                        });
                    },
                    "{COPY}"
                }
            }
            if let Some(text) = status() {
                p { id: "handoff-copy-status", role: "status", class: "mt-2", "{text}" }
            }
            if !delivered {
                p { id: "handoff-not-delivered", class: "mt-2", "{NOT_DELIVERED}" }
            }
            pre { id: "handoff-export-json", class: "mt-2 overflow-auto whitespace-pre rounded border border-rule p-3", "aria-labelledby": "handoff-export-heading", "{bundle_json}" }
        }
    }
}

// ── Browser actions (nothing is sent to the server) ────────────────────────

/// How long the object URL of a download stays valid after the click.
#[cfg(feature = "web")]
const DOWNLOAD_URL_LIFETIME_MS: u32 = 30_000;

/// Saves the exact string as an `application/json` file: no byte-order mark
/// and no line break are added.
#[cfg(feature = "web")]
fn download_json(json: &str, file_name: &str) {
    use wasm_bindgen::JsCast;
    let Some(document) = web_sys::window().and_then(|window| window.document()) else {
        return;
    };
    let Some(body) = document.body() else {
        return;
    };
    let parts = js_sys::Array::of1(&wasm_bindgen::JsValue::from_str(json));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type("application/json");
    let Ok(blob) = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options) else {
        return;
    };
    let Ok(url) = web_sys::Url::create_object_url_with_blob(&blob) else {
        return;
    };
    if let Some(anchor) = document
        .create_element("a")
        .ok()
        .and_then(|element| element.dyn_into::<web_sys::HtmlAnchorElement>().ok())
    {
        anchor.set_href(&url);
        anchor.set_download(file_name);
        if body.append_child(&anchor).is_ok() {
            anchor.click();
            anchor.remove();
        }
    }
    // The browser may read the object URL well after the click returns.
    wasm_bindgen_futures::spawn_local(async move {
        gloo_timers::future::TimeoutFuture::new(DOWNLOAD_URL_LIFETIME_MS).await;
        let _ = web_sys::Url::revoke_object_url(&url);
    });
}

#[cfg(not(feature = "web"))]
fn download_json(_json: &str, _file_name: &str) {}

/// Writes the text to the clipboard; `false` when the Clipboard API is
/// missing (as on a plain-HTTP origin) or refuses.
#[cfg(feature = "web")]
fn copy_json(json: &str) -> impl core::future::Future<Output = bool> {
    let promise = web_sys::window().and_then(|window| {
        let clipboard = window.navigator().clipboard();
        // Outside a secure context `navigator.clipboard` is undefined.
        let present = {
            let value: &wasm_bindgen::JsValue = clipboard.as_ref();
            !value.is_undefined() && !value.is_null()
        };
        present.then(|| clipboard.write_text(json))
    });
    async move {
        match promise {
            Some(promise) => wasm_bindgen_futures::JsFuture::from(promise).await.is_ok(),
            None => false,
        }
    }
}

#[cfg(not(feature = "web"))]
fn copy_json(_json: &str) -> impl core::future::Future<Output = bool> {
    core::future::ready(false)
}

/// Selects the exported JSON so the member can copy it with the keyboard;
/// `true` only when the selection was made.
#[cfg(feature = "web")]
fn select_export_json() -> bool {
    let Some(window) = web_sys::window() else {
        return false;
    };
    let Some(document) = window.document() else {
        return false;
    };
    let Some(element) = document.get_element_by_id("handoff-export-json") else {
        return false;
    };
    let Ok(range) = document.create_range() else {
        return false;
    };
    if range.select_node_contents(&element).is_err() {
        return false;
    }
    let Ok(Some(selection)) = window.get_selection() else {
        return false;
    };
    selection.remove_all_ranges().is_ok()
        && selection.add_range(&range).is_ok()
        && selection.range_count() > 0
}

#[cfg(not(feature = "web"))]
fn select_export_json() -> bool {
    false
}
