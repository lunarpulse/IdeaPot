//! Posting a chosen original to the topic's attachment route before the
//! request that registers it. Transport only: what the member is told about
//! a failure is the form's (`form.rs`), so nothing here is worded.

use ideapot_kernel::Uuid;
use ideapot_wire::workbench::MaterialAttachmentWire;

/// Why posting an original to the upload route did not return an attachment.
#[derive(Debug, PartialEq, Eq)]
pub(crate) enum UploadFailure {
    /// The server refused the file (413/422) with this plain-text reason.
    Rejected(String),
    /// The topic is not accessible.
    NotFound,
    /// Network or storage failure; submitting again uploads again.
    Unavailable,
}

/// Maps a non-success upload response to its form outcome.
pub(crate) fn upload_failure(status: u16, body: &str) -> UploadFailure {
    match status {
        404 => UploadFailure::NotFound,
        413 | 422 if !body.trim().is_empty() => UploadFailure::Rejected(body.trim().to_owned()),
        _ => UploadFailure::Unavailable,
    }
}

/// Posts the original bytes before commit; the command then carries only the returned `BlobRef`.
#[cfg(feature = "web")]
pub(crate) async fn upload_original(
    topic_id: Uuid,
    filename: &str,
    bytes: &[u8],
) -> Result<MaterialAttachmentWire, UploadFailure> {
    use wasm_bindgen::JsCast;
    use wasm_bindgen_futures::JsFuture;
    let window = web_sys::window().ok_or(UploadFailure::Unavailable)?;
    let url = format!(
        "/api/topics/{topic_id}/attachments?filename={}",
        String::from(js_sys::encode_uri_component(filename))
    );
    let init = web_sys::RequestInit::new();
    init.set_method(crate::machine_text::HTTP_POST);
    init.set_credentials(web_sys::RequestCredentials::SameOrigin);
    init.set_body(&js_sys::Uint8Array::from(bytes));
    let response: web_sys::Response = JsFuture::from(window.fetch_with_str_and_init(&url, &init))
        .await
        .ok()
        .and_then(|value| value.dyn_into().ok())
        .ok_or(UploadFailure::Unavailable)?;
    let text = JsFuture::from(response.text().map_err(|_| UploadFailure::Unavailable)?)
        .await
        .map_err(|_| UploadFailure::Unavailable)?
        .as_string()
        .unwrap_or_default();
    if response.status() == 200 {
        serde_json::from_str(&text).map_err(|_| UploadFailure::Unavailable)
    } else {
        Err(upload_failure(response.status(), &text))
    }
}

#[cfg(not(feature = "web"))]
pub(crate) async fn upload_original(
    _topic_id: Uuid,
    _filename: &str,
    _bytes: &[u8],
) -> Result<MaterialAttachmentWire, UploadFailure> {
    // Nothing is uploaded outside the browser: no answer, as a refused
    // connection gives none.
    Err(upload_failure(0, ""))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn upload_rejections_carry_the_server_reason_and_others_stay_retryable() {
        assert_eq!(
            upload_failure(413, " The image exceeds the input size limit \n"),
            UploadFailure::Rejected("The image exceeds the input size limit".into())
        );
        assert_eq!(
            upload_failure(422, "The file is not a PDF"),
            UploadFailure::Rejected("The file is not a PDF".into())
        );
        // Without a reason, a refusal is not one the member can act on.
        assert_eq!(upload_failure(413, "  "), UploadFailure::Unavailable);
        assert_eq!(upload_failure(404, ""), UploadFailure::NotFound);
        assert_eq!(upload_failure(500, "boom"), UploadFailure::Unavailable);
    }
}
