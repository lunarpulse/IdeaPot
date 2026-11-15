// Copyright 2024 IdeaPot contributors. SPDX-License-Identifier: MIT
//! Exporting the previewed bundle: the export request is exactly the request
//! the shown preview was made with plus its `bundle_sha256`, under one fresh
//! command id per attempt. The server judges it again and records it only
//! when it rebuilds exactly those bytes; the answer carries the exported
//! bytes, which the member downloads or copies in the browser. Neither is
//! recorded: exported is not delivered. The execution area that sends it is
//! `handoff_area`'s; the state is the frame's (`handoff_forms`).
use super::attempt::{command_failure, known_text, Attempt, CommandFailure, ReadState, Settled};
use super::redelivery::redelivery_message;
use crate::handoff_forms::Shown;
use crate::i18n::Msg;
use dioxus::prelude::*;
use ideapot_kernel::Uuid;
use ideapot_wire::delivery::*;

/// The export's own refusals; the target, purpose and item refusals are the
/// preview's ([`super::preview_refusal`]).
pub(crate) const EXPORT_TEXTS: [&str; 4] = [
    HANDOFF_PREVIEW_AGAIN,
    HANDOFF_CONFIRM_EVERY_ITEM,
    HANDOFF_NOT_ALL_INCLUDED,
    HANDOFF_BUNDLE_CHANGED,
];

pub(crate) fn download_name(export: u64) -> String {
    format!("ideapot-handoff-export-{export}.json")
}

/// The digest to export, or why the shown preview cannot be exported.
pub(crate) fn export_gate(preview: Option<&HandoffPreviewWire>) -> Result<&str, Msg> {
    let preview = preview.ok_or(Msg::PreviewFirst)?;
    if !preview.exportable {
        return Err(Msg::ConfirmAndPreview);
    }
    preview
        .bundle_sha256
        .as_deref()
        .ok_or(Msg::ConfirmAndPreview)
}

/// Exactly the request the preview was made with, its digest and the
/// attempt's command id.
pub(crate) fn export_request(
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

pub(crate) fn export_failure(error: &ServerFnError) -> CommandFailure {
    if let ServerFnError::ServerError { message, .. } = error {
        if let Some(text) = redelivery_message(message) {
            return CommandFailure::Told(text);
        }
    }
    command_failure(error, Msg::ExportConflict, |message| {
        known_text(&EXPORT_TEXTS, message).or_else(|| super::preview_refusal(message))
    })
}

/// The last definite answer to an export.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ExportOutcome {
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
    Refused(Msg),
    /// A refusal of a re-delivery, in the server's sentence (it names an
    /// export number).
    Declined(String),
}

/// The export command, owned by the topic frame.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct ExportState {
    pub(crate) attempt: Attempt<HandoffExportRequestWire>,
    pub(crate) outcome: Option<ExportOutcome>,
    /// While the outcome is unknown, `Export bundle` was pressed with a
    /// choice that differs from the retained request: nothing was sent.
    pub(crate) edited: bool,
}

impl ExportState {
    /// A new export of the shown preview, or `None` when one is in flight or
    /// unconfirmed, or when the preview cannot be exported (its guidance
    /// becomes the outcome).
    pub(crate) fn start(
        &mut self,
        shown: Option<&Shown>,
    ) -> Option<(HandoffExportRequestWire, u64)> {
        if self.attempt.busy() {
            return None;
        }
        let shown = match shown {
            Some(shown) => shown,
            None => {
                self.outcome = Some(ExportOutcome::Refused(Msg::PreviewFirst));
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
    pub(crate) fn recover(&mut self) -> Option<(HandoffExportRequestWire, u64)> {
        self.edited = false;
        self.attempt.recover()
    }

    pub(crate) fn settle(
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
    pub(crate) fn shows_bytes(&self) -> bool {
        matches!(self.outcome, Some(ExportOutcome::Exported { .. }))
    }

    /// The bytes are shown only right after the answer: a change that can
    /// alter what was judged (a `HANDOFF_KINDS` change of this topic, or an
    /// explicit read again) replaces them with the record's number alone.
    /// The retained request and the record stay.
    pub(crate) fn topic_changed(&mut self) {
        if let Some(ExportOutcome::Exported { export, .. }) = self.outcome {
            self.outcome = Some(ExportOutcome::Recorded { export });
        }
    }

    /// Whether a read in state `read` changes anything here.
    pub(crate) fn affected_by(&self, read: ReadState) -> bool {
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
    pub(crate) fn after_read(&mut self, read: ReadState) {
        match read {
            ReadState::Loading | ReadState::Ready => {}
            ReadState::Failed => self.topic_changed(),
            ReadState::Denied => {
                self.attempt.forget();
                self.outcome = None;
                self.edited = false;
            }
        }
    }
}

/// What a copy attempt says.
pub(crate) fn copy_status(copied: bool, selected: bool) -> Msg {
    match (copied, selected) {
        (true, _) => Msg::JsonCopied,
        (false, true) => Msg::CopyFailedSelected,
        (false, false) => Msg::CopyFailedUnselected,
    }
}

// ── Browser actions (nothing is sent to the server) ────────────────────────

/// How long the object URL of a download stays valid after the click.
#[cfg(feature = "web")]
const DOWNLOAD_URL_LIFETIME_MS: u32 = 30_000;

/// Saves the exact string as an `application/json` file: no byte-order mark
/// and no line break are added.
#[cfg(feature = "web")]
pub(crate) fn download_json(json: &str, file_name: &str) {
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
pub(crate) fn download_json(_json: &str, _file_name: &str) {}

/// Writes the text to the clipboard; `false` when the Clipboard API is
/// missing (as on a plain-HTTP origin) or refuses.
#[cfg(feature = "web")]
pub(crate) fn copy_json(json: &str) -> impl core::future::Future<Output = bool> {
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
pub(crate) fn copy_json(_json: &str) -> impl core::future::Future<Output = bool> {
    core::future::ready(false)
}

/// Selects the exported JSON so the member can copy it with the keyboard;
/// `true` only when the selection was made.
#[cfg(feature = "web")]
pub(crate) fn select_export_json() -> bool {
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
pub(crate) fn select_export_json() -> bool {
    false
}
